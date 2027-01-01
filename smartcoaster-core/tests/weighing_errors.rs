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

//! CT-WGH, in part: a scale that does not answer is reported to the error log. NVM-08.
//!
//! The error log is a `static`, so each test begins with `clean_start`, inside `run_slowly`.

mod common;

use common::errors::{clean_start, logged, run_with};
use common::{leak, run_slowly, wait_ms};
use embassy_sync::pubsub::PubSubChannel;
use smartcoaster_core::application::weighing_manager::WeighingManager;
use smartcoaster_core::storage::error_log::ErrorKind;
use smartcoaster_core::weight::WeighingSystem;
use smartcoaster_core::weight::messaging::{WeightChannel, WeightRequestChannel};
use smartcoaster_test_macros::req;
use std::cell::Cell;

struct Scale<'a>(&'a Cell<bool>);

impl WeighingSystem for Scale<'_> {
    type Error = ();

    async fn stabilize_measurements(&mut self) -> Result<(), ()> {
        unimplemented!()
    }

    async fn tare(&mut self) -> Result<(), ()> {
        unimplemented!()
    }

    async fn calibrate(&mut self, _: f32) -> Result<(), ()> {
        unimplemented!()
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, ()> {
        if self.0.get() { Err(()) } else { Ok(1.0) }
    }

    async fn get_reading(&mut self) -> Result<f32, ()> {
        unimplemented!()
    }
}

#[test]
#[req("NVM-08")]
fn a_scale_that_does_not_answer() {
    run_slowly(async {
        clean_start();
        let requests: &WeightRequestChannel = leak(PubSubChannel::new());
        let weights: &WeightChannel = leak(PubSubChannel::new());
        let is_broken = Cell::new(false);
        let mut task = WeighingManager::new(
            requests.subscriber().unwrap(),
            weights.publisher().unwrap(),
            Scale(&is_broken),
        );
        run_with(task.run(), async {
            wait_ms(1100).await;
            assert_eq!(logged(), []);
            is_broken.set(true);
            wait_ms(10_000).await;
            assert_eq!(logged(), [(ErrorKind::ScaleNotAnswering, 1, None)]);
            is_broken.set(false);
            wait_ms(1000).await;
            assert_eq!(logged(), [(ErrorKind::ScaleNotAnswering, 1, Some(10))]);
        })
        .await;
    });
}
