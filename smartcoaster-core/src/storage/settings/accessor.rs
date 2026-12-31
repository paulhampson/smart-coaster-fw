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

use crate::logging::{error, trace};
use crate::storage::settings::messaging::{SettingData, SettingsMessage};
use crate::storage::settings::settings_store::{SETTINGS_STORE, StoredSettings};
use crate::storage::settings::{SettingError, SettingValue, SettingsAccessor, SettingsAccessorId};
use crate::storage::storage_manager::{StorageManager, wait_for_storage_initialisation};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::{Duration, Timer};

pub struct FlashSettingsAccessor<S: 'static> {
    nv_storage: &'static Mutex<CriticalSectionRawMutex, S>,
}

impl<S> FlashSettingsAccessor<S>
where
    S: StorageManager + Send,
{
    pub fn new(nv_storage: &'static Mutex<CriticalSectionRawMutex, S>) -> Self {
        Self { nv_storage }
    }
}

impl<S> SettingsAccessor for FlashSettingsAccessor<S>
where
    S: StorageManager + Send,
{
    type Error = SettingError;

    async fn get_setting(&self, setting: SettingsAccessorId) -> Option<SettingValue> {
        wait_for_settings_initialisation(self.nv_storage).await;
        let settings = SETTINGS_STORE.lock().await;
        match setting {
            SettingsAccessorId::SystemLedBrightness => settings.get_setting(
                StoredSettings::SystemLedBrightness(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::SystemDisplayBrightness => settings.get_setting(
                StoredSettings::SystemDisplayBrightness(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::WeighingSystemTareOffset => settings.get_setting(
                StoredSettings::WeighingSystemTareOffset(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::WeighingSystemCalibrationGradient => settings.get_setting(
                StoredSettings::WeighingSystemCalibrationGradient(SettingValue::Default)
                    .discriminant(),
            ),
            SettingsAccessorId::WeighingSystemBitsToDiscard => settings.get_setting(
                StoredSettings::WeighingSystemBitsToDiscard(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::MonitoringTargetType => settings.get_setting(
                StoredSettings::MonitoringTargetType(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::MonitoringTargetDaily => settings.get_setting(
                StoredSettings::MonitoringTargetDaily(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::DisplayTimeoutMinutes => settings.get_setting(
                StoredSettings::DisplayTimeoutMinutes(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::MonitoringDailyTargetTime => settings.get_setting(
                StoredSettings::MonitoringDailyTargetTime(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::MonitoringTargetHourly => settings.get_setting(
                StoredSettings::MonitoringTargetHourly(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::MonitoringDisplayIndex => settings.get_setting(
                StoredSettings::MonitoringDisplayIndex(SettingValue::Default).discriminant(),
            ),
            SettingsAccessorId::EmptyCoasterLimitGrams => settings.get_setting(
                StoredSettings::EmptyCoasterLimitGrams(SettingValue::Default).discriminant(),
            ),
        }
    }

    async fn save_setting(
        &self,
        setting: SettingsAccessorId,
        value: SettingValue,
    ) -> Result<(), Self::Error> {
        let setting_obj = match setting {
            SettingsAccessorId::SystemLedBrightness => StoredSettings::SystemLedBrightness(value),
            SettingsAccessorId::SystemDisplayBrightness => {
                StoredSettings::SystemDisplayBrightness(value)
            }
            SettingsAccessorId::WeighingSystemTareOffset => {
                StoredSettings::WeighingSystemTareOffset(value)
            }
            SettingsAccessorId::WeighingSystemCalibrationGradient => {
                StoredSettings::WeighingSystemCalibrationGradient(value)
            }
            SettingsAccessorId::WeighingSystemBitsToDiscard => {
                StoredSettings::WeighingSystemBitsToDiscard(value)
            }
            SettingsAccessorId::MonitoringTargetType => StoredSettings::MonitoringTargetType(value),
            SettingsAccessorId::MonitoringTargetDaily => {
                StoredSettings::MonitoringTargetDaily(value)
            }
            SettingsAccessorId::DisplayTimeoutMinutes => {
                StoredSettings::DisplayTimeoutMinutes(value)
            }
            SettingsAccessorId::MonitoringDailyTargetTime => {
                StoredSettings::MonitoringDailyTargetTime(value)
            }
            SettingsAccessorId::MonitoringTargetHourly => {
                StoredSettings::MonitoringTargetHourly(value)
            }
            SettingsAccessorId::MonitoringDisplayIndex => {
                StoredSettings::MonitoringDisplayIndex(value)
            }
            SettingsAccessorId::EmptyCoasterLimitGrams => {
                StoredSettings::EmptyCoasterLimitGrams(value)
            }
        };

        let mut settings = SETTINGS_STORE.lock().await;
        settings.queue_settings_save(setting_obj)?;

        let setting_data = SettingData {
            setting_id: setting,
            value,
        };
        settings.alert_system(SettingsMessage::Change(setting_data));

        Ok(())
    }
}

pub async fn initialise_settings(nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>) {
    wait_for_storage_initialisation(nv_storage).await;
    let mut settings = SETTINGS_STORE.lock().await;
    settings.initialise(nv_storage).await;
}

pub async fn wait_for_settings_initialisation(
    nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>,
) {
    wait_for_storage_initialisation(nv_storage).await;
    loop {
        {
            let settings = SETTINGS_STORE.lock().await;
            if settings.is_initialized() {
                trace!("Settings available");
                return;
            }
        }
        Timer::after(Duration::from_millis(200)).await;
    }
}

pub async fn process_save_queue(nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>) {
    let mut settings = SETTINGS_STORE.lock().await;
    let _ = settings
        .process_queued_saves(nv_storage)
        .await
        .map_err(|e| error!("Unable to process queued settings_menu saves - {:?}", e));
}
