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

//! CT-DSP: when the display manager redraws the screen. DSP-18.
//!
//! One test only, because the time is shared through a `static`.

mod common;

use common::display::{APPLICATION, Panel, display_manager};
use common::{MemorySettings, run_slowly, wait_ms};
use embassy_futures::select::select;
use embassy_time::{Duration, Instant};
use smartcoaster_core::application::application_state::ApplicationState;
use smartcoaster_core::application::messaging::ApplicationMessage;
use smartcoaster_core::hmi::messaging::HmiMessage;
use smartcoaster_core::hmi::rotary_encoder::Direction;
use smartcoaster_test_macros::req;

const TURN: ApplicationMessage =
    ApplicationMessage::HmiInput(HmiMessage::EncoderUpdate(Direction::Clockwise));

/// Waits for the next frame, and gives the time that it came.
async fn next_frame(panel: &Panel) -> Instant {
    let frames = panel.frames();
    while panel.frames() == frames {
        wait_ms(1).await;
    }
    Instant::now()
}

#[test]
#[req("DSP-18")]
fn a_change_just_after_a_redraw_is_shown_soon() {
    let panel = Panel::default();
    let settings = &MemorySettings::with(&[]);

    run_slowly(async {
        let mut manager = display_manager(&panel, &settings).await;
        let application = APPLICATION.publisher().unwrap();
        select(manager.run(), async {
            let menu = ApplicationMessage::ApplicationStateUpdate(ApplicationState::Settings);
            wait_ms(1000).await;
            next_frame(&panel).await;
            wait_ms(50).await;
            let frames = panel.frames();
            application.publish(menu).await;
            // Longer than the pause, but before the next regular redraw, which would be counted too
            wait_ms(100).await;
            assert_eq!(panel.frames(), frames + 1, "the new screen is drawn once");
            wait_ms(1000).await;

            // Three steps within the pause after a redraw
            let last = next_frame(&panel).await;
            let (before, frames) = (panel.frame(), panel.frames());
            for _ in 0..3 {
                wait_ms(5).await;
                application.publish(TURN).await;
            }
            let pause = next_frame(&panel).await - last;
            assert!(panel.frame() != before, "the steps are not on the screen");
            assert!(pause >= Duration::from_millis(32), "only {pause} apart");
            assert!(pause <= Duration::from_millis(36), "shown after {pause}");
            assert_eq!(panel.frames(), frames + 1, "the steps share one redraw");

            // It does not go on redrawing at that rate
            let frames = panel.frames();
            wait_ms(1000).await;
            let more = panel.frames() - frames;
            assert!((4..=7).contains(&more), "{more} redraws in a second");
        })
        .await;
    });
}
