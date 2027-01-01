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

use crate::hmi::debouncer::Debouncer;
use crate::hmi::messaging::HmiChannelPublisher;
use crate::hmi::messaging::HmiMessage;
use crate::hmi::rotary_encoder::RotaryEncoder;
use crate::logging::{Debug2Format, trace};
use core::convert::Infallible;
use embassy_futures::join::join;
use embedded_hal::digital::{InputPin, PinState};
use embedded_hal_async::digital::Wait;

const PRESSED_LEVEL: PinState = PinState::Low;

/// Sends a message for each press, release and encoder step. The button and the encoder are waited for separately, so that
/// neither can interrupt the other.
pub async fn hmi_input_handler(
    hmi_event_channel: HmiChannelPublisher<'_>,
    mut debounced_btn: Debouncer<impl InputPin<Error = Infallible> + Wait>,
    rotary_encoder: &mut impl RotaryEncoder,
) {
    let button = async {
        let mut was_pressed = false; // a button that is already held must be released before it counts
        debounced_btn.wait_for_change().await;
        loop {
            let pressed = debounced_btn.wait_for_change().await == PRESSED_LEVEL;
            if pressed != was_pressed {
                was_pressed = pressed;
                trace!("Button pressed: {}", pressed);
                hmi_event_channel.publish_immediate(HmiMessage::PushButtonPressed(pressed));
            }
        }
    };
    let encoder = async {
        loop {
            let direction = rotary_encoder.state_change().await;
            trace!("Encoder moved: {}", Debug2Format(&direction));
            hmi_event_channel.publish_immediate(HmiMessage::EncoderUpdate(direction));
        }
    };
    join(button, encoder).await;
}
