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

//! What a coaster has stored after an update, made with the code of the application.

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use smartcoaster_core::storage::historical::manager::move_former_log;
use smartcoaster_core::storage::layout;
use smartcoaster_core::storage::storage_manager::StorageManager;
use smartcoaster_on_target::stored::{PARTS, before_the_update, log, open, run};

#[derive(Clone, Copy, PartialEq)]
pub enum Stored {
    Everything,
    NotMoved,
    WithoutLastDrink,
    WithoutSettings,
}

/// The contents of [`PARTS`].
pub fn updated(what: Stored) -> Vec<Vec<u8>> {
    let start = layout::PARTITION.start;
    let mut partition = vec![0xFF; layout::PARTITION.len()];
    let (address, data) = before_the_update();
    let at = (address - 0x1000_0000 - start) as usize;
    partition[at..][..data.len()].copy_from_slice(&data);

    if what != Stored::NotMoved {
        run(async {
            let storage = open(&mut partition).await;
            let storage = Mutex::<CriticalSectionRawMutex, _>::new(storage);
            let former = log(layout::FORMER_CONSUMPTION_LOG);
            let log = log(layout::CONSUMPTION_LOG);
            move_former_log(&storage, &former, &log).await.unwrap();
            if what == Stored::WithoutSettings {
                storage.lock().await.clear_data().await.unwrap();
            }
        });
    }
    let parts = PARTS.map(|(address, size)| {
        let at = (address - 0x1000_0000 - start) as usize;
        partition[at..][..size].to_vec()
    });
    let mut parts = parts.to_vec();
    if what == Stored::WithoutLastDrink {
        // The newest record is the last one that is not blank
        let end = parts[0][..4000]
            .iter()
            .rposition(|byte| *byte != 0xFF)
            .unwrap();
        parts[0][end - 30..=end].fill(0xFF);
    }
    parts
}
