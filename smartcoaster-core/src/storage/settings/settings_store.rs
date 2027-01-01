// Copyright (C) 2026 Paul Hampson
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License version 3 as  published by the
// Free Software Foundation.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE.  See the GNU General Public License for more
// details.
//
// You should have received a copy of the GNU General Public License along with
// this program.  If not, see <https://www.gnu.org/licenses/>.

use crate::logging::{Debug2Format, debug, warn};
use crate::storage::error_log::{ERROR_LOG, ErrorKind};
use crate::storage::settings::messaging::SettingsMessage;
use crate::storage::settings::messaging::{SETTINGS_CHANNEL, SettingsChannelPublisher};
use crate::storage::settings::{SettingError, SettingValue};
use crate::storage::storage_manager::StorageManager;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use heapless::{FnvIndexMap, Vec};
use strum::{EnumCount, EnumIter, IntoEnumIterator};

pub static SETTINGS_STORE: SettingsManagerMutex = Mutex::new(SettingsManager::new());

pub type SettingsManagerMutex = Mutex<CriticalSectionRawMutex, SettingsManager>;

type SettingKey = u16;
#[repr(u16)]
#[derive(Clone, PartialEq, EnumCount, EnumIter, Debug)]
pub enum StoredSettings {
    WeighingSystemTareOffset(SettingValue) = 0,
    WeighingSystemCalibrationGradient(SettingValue) = 1,
    SystemLedBrightness(SettingValue) = 2,
    SystemDisplayBrightness(SettingValue) = 3,
    WeighingSystemBitsToDiscard(SettingValue) = 4,
    MonitoringTargetType(SettingValue) = 5,
    MonitoringTargetDaily(SettingValue) = 6,
    DisplayTimeoutMinutes(SettingValue) = 7,
    MonitoringDailyTargetTime(SettingValue) = 8,
    MonitoringTargetHourly(SettingValue) = 9,
    MonitoringDisplayIndex(SettingValue) = 10,
    EmptyCoasterLimitGrams(SettingValue) = 11,
    // 12 is in use: `CLEAR_MARK_KEY` of the log
}

impl StoredSettings {
    pub(crate) fn discriminant(&self) -> u16 {
        // SAFETY: Because `Self` is marked `repr(u8)`, its layout is a `repr(C)` `union`
        // between `repr(C)` structs, each of which has the `u8` discriminant as its first
        // field, so we can read the discriminant without offsetting the pointer.
        unsafe { *<*const _>::from(self).cast::<u16>() }
    }

    fn value(&self) -> SettingValue {
        match self {
            StoredSettings::WeighingSystemTareOffset(v) => *v,
            StoredSettings::WeighingSystemCalibrationGradient(v) => *v,
            StoredSettings::SystemLedBrightness(v) => *v,
            StoredSettings::SystemDisplayBrightness(v) => *v,
            StoredSettings::WeighingSystemBitsToDiscard(v) => *v,
            StoredSettings::MonitoringTargetType(v) => *v,
            StoredSettings::MonitoringTargetDaily(v) => *v,
            StoredSettings::DisplayTimeoutMinutes(v) => *v,
            StoredSettings::MonitoringDailyTargetTime(v) => *v,
            StoredSettings::MonitoringTargetHourly(v) => *v,
            StoredSettings::MonitoringDisplayIndex(v) => *v,
            StoredSettings::EmptyCoasterLimitGrams(v) => *v,
        }
    }
}

pub struct SettingsManager {
    settings_cache: FnvIndexMap<
        SettingKey,
        Option<SettingValue>,
        { StoredSettings::COUNT.next_power_of_two() },
    >,
    settings_initialised: bool,
    /// Changes that are not in flash yet, the oldest first. There is at most one for each setting, so it cannot be full
    waiting: Vec<StoredSettings, { StoredSettings::COUNT }>,
    settings_publisher: Option<SettingsChannelPublisher<'static>>,
}

impl SettingsManager {
    pub const fn new() -> Self {
        Self {
            settings_cache: FnvIndexMap::new(),
            settings_initialised: false,
            waiting: Vec::new(),
            settings_publisher: None,
        }
    }

    pub async fn initialise(
        &mut self,
        nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    ) {
        self.settings_publisher = Some(SETTINGS_CHANNEL.publisher().unwrap());

        for setting in StoredSettings::iter() {
            let value = self.load_setting_from_flash(&setting, nv_storage).await;
            if let Ok(setting_value) = value {
                let _ = self
                    .settings_cache
                    .insert(setting.discriminant(), setting_value);
            } else {
                let _ = self.settings_cache.insert(setting.discriminant(), None);
            }
        }

        self.settings_initialised = true;
        debug!("Settings initialised");
    }

    pub fn is_initialized(&self) -> bool {
        self.settings_publisher.is_some() && self.settings_initialised
    }

    async fn save_setting(
        &mut self,
        setting: StoredSettings,
        nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    ) -> Result<(), SettingError> {
        if !self.is_initialized() {
            warn!("Trying to save settings_menu before initialisation");
            return Err(SettingError::NotInitialized);
        }

        {
            let mut storage = nv_storage.lock().await;
            storage
                .save_key_value_pair(setting.discriminant(), setting.value())
                .await
                .map_err(|e| {
                    warn!("Unable to save setting. Error: {:?}", e);
                    ERROR_LOG.happen(ErrorKind::SettingNotSaved);
                    SettingError::SaveError
                })?;
        }

        let _ = self
            .settings_cache
            .insert(setting.discriminant(), Some(setting.value()));
        debug!("Setting saved - {}", Debug2Format(&setting));

        Ok(())
    }

    pub async fn process_queued_saves(
        &mut self,
        nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    ) -> Result<(), SettingError> {
        while !self.waiting.is_empty() {
            let setting = self.waiting.remove(0);
            self.save_setting(setting, nv_storage).await?;
        }
        Ok(())
    }

    async fn load_setting_from_flash(
        &mut self,
        setting: &StoredSettings,
        nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
    ) -> Result<Option<SettingValue>, SettingError> {
        // this can be called before the settings themselves are initialised, the only requirement
        // is that storage is initialised.

        let mut storage = nv_storage.lock().await;
        if !storage.is_initialized() {
            warn!("Called load setting prior to storage being initialised.");
            return Err(SettingError::NotInitialized);
        }

        let value = storage
            .read_key_value_pair::<SettingValue>(setting.discriminant())
            .await
            .map_err(|e| {
                warn!("Unable to load setting. Error: {:?}", e);
                SettingError::RetrieveError
            })?;
        Ok(value)
    }

    /// The latest value, also if it is not in flash yet.
    pub fn get_setting(&self, setting_id: u16) -> Option<SettingValue> {
        let mut waiting = self.waiting.iter();
        if let Some(setting) = waiting.find(|setting| setting.discriminant() == setting_id) {
            return Some(setting.value());
        }
        self.settings_cache
            .get(&setting_id)
            .cloned()
            .unwrap_or(None)
    }

    /// Takes the place of an earlier change of the same setting. The storage task can be busy for many seconds, so a change
    /// must never be refused.
    pub fn queue_settings_save(&mut self, setting: StoredSettings) {
        self.waiting
            .retain(|earlier| earlier.discriminant() != setting.discriminant());
        let queued = self.waiting.push(setting);
        debug_assert!(queued.is_ok(), "there is room for every setting");
    }

    pub fn is_save_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub fn alert_system(&mut self, message: SettingsMessage) {
        if let Some(publisher) = &self.settings_publisher {
            publisher.publish_immediate(message);
        }
    }
}
