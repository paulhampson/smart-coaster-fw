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

/// How often a task that needs a setting looks whether the settings have been read from flash
const CHECK_INTERVAL: Duration = Duration::from_millis(5);

pub struct FlashSettingsAccessor;

impl SettingsAccessor for FlashSettingsAccessor {
    type Error = SettingError;

    async fn get_setting(&self, setting: SettingsAccessorId) -> Option<SettingValue> {
        wait_for_settings_initialisation().await;
        let key = match setting {
            SettingsAccessorId::SystemLedBrightness => {
                StoredSettings::SystemLedBrightness(SettingValue::Default)
            }
            SettingsAccessorId::SystemDisplayBrightness => {
                StoredSettings::SystemDisplayBrightness(SettingValue::Default)
            }
            SettingsAccessorId::WeighingSystemTareOffset => {
                StoredSettings::WeighingSystemTareOffset(SettingValue::Default)
            }
            SettingsAccessorId::WeighingSystemCalibrationGradient => {
                StoredSettings::WeighingSystemCalibrationGradient(SettingValue::Default)
            }
            SettingsAccessorId::WeighingSystemBitsToDiscard => {
                StoredSettings::WeighingSystemBitsToDiscard(SettingValue::Default)
            }
            SettingsAccessorId::MonitoringTargetType => {
                StoredSettings::MonitoringTargetType(SettingValue::Default)
            }
            SettingsAccessorId::MonitoringTargetDaily => {
                StoredSettings::MonitoringTargetDaily(SettingValue::Default)
            }
            SettingsAccessorId::DisplayTimeoutMinutes => {
                StoredSettings::DisplayTimeoutMinutes(SettingValue::Default)
            }
            SettingsAccessorId::MonitoringDailyTargetTime => {
                StoredSettings::MonitoringDailyTargetTime(SettingValue::Default)
            }
            SettingsAccessorId::MonitoringTargetHourly => {
                StoredSettings::MonitoringTargetHourly(SettingValue::Default)
            }
            SettingsAccessorId::MonitoringDisplayIndex => {
                StoredSettings::MonitoringDisplayIndex(SettingValue::Default)
            }
            SettingsAccessorId::EmptyCoasterLimitGrams => {
                StoredSettings::EmptyCoasterLimitGrams(SettingValue::Default)
            }
        };
        SETTINGS_STORE.with(|settings| settings.get_setting(key.discriminant()))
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

        let setting_data = SettingData {
            setting_id: setting,
            value,
        };
        SETTINGS_STORE.with(|settings| {
            settings.queue_settings_save(setting_obj);
            settings.alert_system(SettingsMessage::Change(setting_data));
        });

        Ok(())
    }
}

pub async fn initialise_settings(nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>) {
    wait_for_storage_initialisation(nv_storage).await;
    SETTINGS_STORE.initialise(nv_storage).await;
}

/// Does not need the storage itself, which can be in use for seconds while a log is read.
async fn wait_for_settings_initialisation() {
    while !SETTINGS_STORE.with(|settings| settings.is_initialized()) {
        Timer::after(CHECK_INTERVAL).await;
    }
    trace!("Settings available");
}

/// Whether a changed setting is not in flash yet. It can be read already.
pub async fn is_save_waiting() -> bool {
    SETTINGS_STORE.with(|settings| settings.is_save_waiting())
}

pub async fn process_save_queue(nv_storage: &Mutex<CriticalSectionRawMutex, impl StorageManager>) {
    let _ = SETTINGS_STORE
        .process_queued_saves(nv_storage)
        .await
        .map_err(|e| error!("Unable to process queued settings_menu saves - {:?}", e));
}
