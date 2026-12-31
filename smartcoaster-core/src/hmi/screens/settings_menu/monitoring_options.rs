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

use crate::logging::{Debug2Format, warn};
use crate::storage::settings::SettingValue;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MonitoringTargetPeriodOptions {
    Daily,
    Hourly,
}

#[allow(dead_code)]
impl MonitoringTargetPeriodOptions {
    pub fn option_strings() -> &'static [&'static str] {
        &["Daily", "Hourly"]
    }

    /// The target type for the stored setting. It is daily if none is stored, or one that is not known, such as from a later
    /// firmware version.
    pub fn from_setting(setting: Option<SettingValue>) -> Self {
        let option = match setting {
            None => return Self::Daily,
            Some(SettingValue::SmallUInt(id)) => Self::try_from(id).ok(),
            Some(_) => None,
        };
        option.unwrap_or_else(|| {
            warn!(
                "Unknown target type, using daily: {}",
                Debug2Format(&setting)
            );
            Self::Daily
        })
    }

    pub fn units(&self) -> &'static str {
        match self {
            MonitoringTargetPeriodOptions::Daily => "ml/day",
            MonitoringTargetPeriodOptions::Hourly => "ml/hour",
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            MonitoringTargetPeriodOptions::Daily => "Daily Target",
            MonitoringTargetPeriodOptions::Hourly => "Hourly Target",
        }
    }
}

impl TryFrom<usize> for MonitoringTargetPeriodOptions {
    type Error = ();
    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Daily),
            1 => Ok(Self::Hourly),
            _ => Err(()),
        }
    }
}

impl TryFrom<u8> for MonitoringTargetPeriodOptions {
    type Error = ();

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Daily),
            1 => Ok(Self::Hourly),
            _ => Err(()),
        }
    }
}

impl From<MonitoringTargetPeriodOptions> for u8 {
    fn from(value: MonitoringTargetPeriodOptions) -> Self {
        match value {
            MonitoringTargetPeriodOptions::Daily => 0,
            MonitoringTargetPeriodOptions::Hourly => 1,
        }
    }
}
