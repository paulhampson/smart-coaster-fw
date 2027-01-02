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

use crate::storage::settings::messaging::{
    SETTINGS_CHANNEL, SettingData, SettingsChannelSubscriber, SettingsMessage,
};
use embassy_sync::pubsub::WaitResult;

pub struct FlashSettingsMonitor {
    settings_subscriber: SettingsChannelSubscriber<'static>,
}

impl FlashSettingsMonitor {
    pub fn new() -> Self {
        Self {
            settings_subscriber: SETTINGS_CHANNEL.subscriber().unwrap(),
        }
    }

    /// Waits for a setting to change. Gives `None` if there were more changes than the channel holds. Any setting may then
    /// have changed, so the caller must read all that it uses again. The changes still waiting are dropped, because what it
    /// reads has them too.
    pub async fn next_change(&mut self) -> Option<SettingData> {
        match self.settings_subscriber.next_message().await {
            WaitResult::Message(SettingsMessage::Change(change)) => Some(change),
            WaitResult::Lagged(_) => {
                while self.settings_subscriber.try_next_message_pure().is_some() {}
                None
            }
        }
    }
}
