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

//! CT-STO, in part: tasks can read settings while the storage is in use for a long time. NVM-02, NVM-05.
//!
//! The settings are shared through a `static`, so this file has only one test.

mod common;

use common::{RamFlash, SharedStorage, Storage, run_slowly, storage_after_restart};
use smartcoaster_core::storage::settings::accessor::{FlashSettingsAccessor, initialise_settings};
use smartcoaster_core::storage::settings::{SettingsAccessor, SettingsAccessorId};
use smartcoaster_test_macros::req;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};

static STORAGE: SharedStorage = SharedStorage::new(Storage::new());

struct Woken(AtomicBool);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// On the coaster, the LED and weighing tasks run in an interrupt on the same core as the storage task. As long as one of
/// them has something to do, the storage task stands still. If they keep waking each other while they wait for the
/// storage, it never carries on, and the coaster hangs.
#[test]
#[req("NVM-02", "NVM-05")]
fn tasks_of_a_higher_priority_do_not_keep_the_storage_task_from_running() {
    run_slowly(async {
        *STORAGE.lock().await = storage_after_restart(&RamFlash::new()).await;
        initialise_settings(&STORAGE).await;

        let _in_use = STORAGE.lock().await;
        let settings = FlashSettingsAccessor;
        let mut leds = pin!(settings.get_setting(SettingsAccessorId::SystemLedBrightness));
        let mut scale = pin!(settings.get_setting(SettingsAccessorId::WeighingSystemTareOffset));
        let woken = [(); 2].map(|_| Arc::new(Woken(AtomicBool::new(true))));
        let wakers = woken.clone().map(Waker::from);
        let mut done = [false; 2];

        let mut rounds = 0;
        while woken.iter().any(|woken| woken.0.load(Ordering::Relaxed)) {
            rounds += 1;
            assert!(rounds < 100, "the two tasks keep waking each other");
            for task in 0..2 {
                if !woken[task].0.swap(false, Ordering::Relaxed) || done[task] {
                    continue;
                }
                let mut context = Context::from_waker(&wakers[task]);
                done[task] = match task {
                    0 => leds.as_mut().poll(&mut context) != Poll::Pending,
                    _ => scale.as_mut().poll(&mut context) != Poll::Pending,
                };
            }
        }
        assert_eq!(
            done, [true; 2],
            "settings can be read while the storage is in use"
        );
    });
}
