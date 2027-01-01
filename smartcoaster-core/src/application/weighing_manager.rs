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

use crate::logging::warn;
use crate::storage::error_log::{ERROR_LOG, ErrorKind};
use crate::weight::WeighingSystem;
use crate::weight::messaging::{
    WeighingError, WeightChannelPublisher, WeightEvents, WeightRequest, WeightRequestSubscriber,
};
use embassy_futures::select::{Either, select};
use embassy_sync::pubsub::WaitResult;
use embassy_time::{Duration, Ticker};

/// Acts as a bridge between the pubsub channel and the real weight scale subsystem
pub struct WeighingManager<WS> {
    weight_request_channel_subscriber: WeightRequestSubscriber<'static>,
    weight_channel_publisher: WeightChannelPublisher<'static>,
    weight_scale: WS,
}

impl<WS> WeighingManager<WS>
where
    WS: WeighingSystem,
{
    pub fn new(
        weight_request_subscriber: WeightRequestSubscriber<'static>,
        weight_channel_publisher: WeightChannelPublisher<'static>,
        weight_scale: WS,
    ) -> Self {
        Self {
            weight_request_channel_subscriber: weight_request_subscriber,
            weight_channel_publisher,
            weight_scale,
        }
    }

    pub async fn run(&mut self) -> ! {
        let mut periodic_timer = Ticker::every(Duration::from_millis(250));
        loop {
            let request_or_timer = select(
                self.weight_request_channel_subscriber.next_message(),
                periodic_timer.next(),
            )
            .await;
            match request_or_timer {
                Either::First(message) => match message {
                    WaitResult::Message(weight_request) => {
                        self.handle_request(weight_request).await;
                    }
                    WaitResult::Lagged(missed) => {
                        warn!("Missed {} messages", missed);
                    }
                },
                Either::Second(_) => {
                    if !self.do_measurement().await {
                        // Waiting for the scale can take longer than the period. Do not catch up on the readings missed
                        periodic_timer.reset();
                    }
                }
            }
        }
    }

    async fn handle_request(&mut self, request: WeightRequest) {
        match request {
            WeightRequest::Stabilisation => {
                match self.weight_scale.stabilize_measurements().await {
                    Ok(..) => self.weight_channel_publisher.publish_immediate(
                        WeightEvents::RequestCompleted(WeightRequest::Stabilisation),
                    ),
                    Err(..) => self.weight_channel_publisher.publish_immediate(
                        WeightEvents::RequestFailed(WeighingError::StabilisationFailed),
                    ),
                }
            }
            WeightRequest::Tare => match self.weight_scale.tare().await {
                Ok(..) => self
                    .weight_channel_publisher
                    .publish_immediate(WeightEvents::RequestCompleted(WeightRequest::Tare)),
                Err(..) => self
                    .weight_channel_publisher
                    .publish_immediate(WeightEvents::RequestFailed(WeighingError::TareFailed)),
            },
            WeightRequest::CalibrationAtMass(mass) => {
                match self.weight_scale.calibrate(mass).await {
                    Ok(..) => self.weight_channel_publisher.publish_immediate(
                        WeightEvents::RequestCompleted(WeightRequest::CalibrationAtMass(mass)),
                    ),
                    Err(..) => self.weight_channel_publisher.publish_immediate(
                        WeightEvents::RequestFailed(WeighingError::CalibrationFailed),
                    ),
                }
            }
            WeightRequest::Weight => {
                self.do_measurement().await;
            }
        }
    }

    /// Gives whether it worked.
    async fn do_measurement(&mut self) -> bool {
        let result = self.weight_scale.get_instantaneous_weight_grams().await;
        ERROR_LOG.report(ErrorKind::ScaleNotAnswering, &result);
        let is_ok = result.is_ok();
        self.weight_channel_publisher
            .publish_immediate(result.map_or(
                WeightEvents::RequestFailed(WeighingError::MeasurementFailed),
                WeightEvents::WeightUpdate,
            ));
        is_ok
    }
}
