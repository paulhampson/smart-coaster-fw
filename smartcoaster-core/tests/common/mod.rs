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

#![allow(
    dead_code,
    reason = "each test program uses a different part of this module"
)]

use core::pin::pin;
use core::task::{Context, Poll, Waker};
use embassy_time::{Duration, MockDriver};
use smartcoaster_core::storage::settings::{
    SettingError, SettingValue, SettingsAccessor, SettingsAccessorId,
};
use std::sync::Mutex;

/// Runs a future to completion, moving the mock clock on by 1 µs each time it has to wait.
pub fn run<F: Future>(future: F) -> F::Output {
    const MAX_POLLS: usize = 1_000_000;
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..MAX_POLLS {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        MockDriver::get().advance(Duration::from_micros(1));
    }
    panic!("future did not finish");
}

/// Settings kept in memory. Stands in for the settings in flash.
#[derive(Default)]
pub struct MemorySettings(Mutex<Vec<(SettingsAccessorId, SettingValue)>>);

impl MemorySettings {
    pub fn with(values: &[(SettingsAccessorId, SettingValue)]) -> Self {
        Self(Mutex::new(values.to_vec()))
    }

    pub fn value(&self, id: SettingsAccessorId) -> Option<SettingValue> {
        let values = self.0.lock().unwrap();
        values.iter().find(|(i, _)| *i == id).map(|(_, v)| *v)
    }
}

impl SettingsAccessor for &MemorySettings {
    type Error = SettingError;

    async fn get_setting(&self, id: SettingsAccessorId) -> Option<SettingValue> {
        self.value(id)
    }

    async fn save_setting(
        &self,
        id: SettingsAccessorId,
        value: SettingValue,
    ) -> Result<(), Self::Error> {
        let mut values = self.0.lock().unwrap();
        values.retain(|(i, _)| *i != id);
        values.push((id, value));
        Ok(())
    }
}
