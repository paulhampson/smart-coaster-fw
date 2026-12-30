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
use embassy_futures::select::{Either, select};
use embedded_hal::digital::{InputPin, PinState};
use embedded_hal_async::digital::Wait;

const PRESSED_LEVEL: PinState = PinState::Low;

pub async fn hmi_input_handler(
    hmi_event_channel: HmiChannelPublisher<'_>,
    mut debounced_btn: Debouncer<impl InputPin<Error = Infallible> + Wait>,
    rotary_encoder: &mut impl RotaryEncoder,
) {
    let mut next_btn_level = PRESSED_LEVEL; // assumes we start unpressed
    loop {
        trace!("Waiting for input");
        let hmi_io_event = select(
            rotary_encoder.state_change(),
            debounced_btn.wait_for_change_to(next_btn_level),
        )
        .await;

        match hmi_io_event {
            Either::First(encoder_moved) => {
                trace!("Encoder moved: {}", Debug2Format(&encoder_moved));
                hmi_event_channel.publish_immediate(HmiMessage::EncoderUpdate(encoder_moved))
            }
            Either::Second(_) => {
                trace!("Button pressed: {}", Debug2Format(&next_btn_level));
                hmi_event_channel.publish_immediate(HmiMessage::PushButtonPressed(
                    next_btn_level == PRESSED_LEVEL,
                ));
                match next_btn_level {
                    PinState::High => next_btn_level = PinState::Low,
                    PinState::Low => next_btn_level = PinState::High,
                }
            }
        }
    }
}
