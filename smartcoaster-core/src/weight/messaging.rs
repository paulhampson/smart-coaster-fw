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

use crate::weight::WeighingSystem;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::pubsub::{PubSubChannel, Publisher, Subscriber};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeighingError {
    StabilisationFailed,
    TareFailed,
    CalibrationFailed,
    MeasurementFailed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeightRequest {
    Stabilisation,
    Tare,
    CalibrationAtMass(f32),
    Weight,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum WeightEvents {
    WeightUpdate(f32),
    RequestFailed(WeighingError),
    RequestCompleted(WeightRequest),
}

const CHANNEL_DEPTH: usize = 10;
const CHANNEL_SUBS: usize = 2;
const CHANNEL_PUBS: usize = 2;

pub type WeightRequestChannel = PubSubChannel<
    CriticalSectionRawMutex,
    WeightRequest,
    CHANNEL_DEPTH,
    CHANNEL_SUBS,
    CHANNEL_PUBS,
>;
pub type WeightRequestSubscriber<'a> = Subscriber<
    'a,
    CriticalSectionRawMutex,
    WeightRequest,
    CHANNEL_DEPTH,
    CHANNEL_SUBS,
    CHANNEL_PUBS,
>;
pub type WeightRequestPublisher<'a> = Publisher<
    'a,
    CriticalSectionRawMutex,
    WeightRequest,
    CHANNEL_DEPTH,
    CHANNEL_SUBS,
    CHANNEL_PUBS,
>;

pub type WeightChannel =
    PubSubChannel<CriticalSectionRawMutex, WeightEvents, CHANNEL_DEPTH, CHANNEL_SUBS, CHANNEL_PUBS>;
pub type WeightChannelSubscriber<'a> = Subscriber<
    'a,
    CriticalSectionRawMutex,
    WeightEvents,
    CHANNEL_DEPTH,
    CHANNEL_SUBS,
    CHANNEL_PUBS,
>;
pub type WeightChannelPublisher<'a> =
    Publisher<'a, CriticalSectionRawMutex, WeightEvents, CHANNEL_DEPTH, CHANNEL_SUBS, CHANNEL_PUBS>;

pub struct WeighingSystemOverChannel {
    weight_event_rx: WeightChannelSubscriber<'static>,
    weight_request_tx: WeightRequestPublisher<'static>,
}

impl WeighingSystemOverChannel {
    pub fn new(
        weight_event_rx: WeightChannelSubscriber<'static>,
        weight_request_tx: WeightRequestPublisher<'static>,
    ) -> Self {
        Self {
            weight_request_tx,
            weight_event_rx,
        }
    }

    /// Sends a request and waits for its reply. Other messages are not the answer, such as an error from before the
    /// request, or one from a regular reading.
    async fn request(
        &mut self,
        request: WeightRequest,
        failure: WeighingError,
    ) -> Result<(), WeighingError> {
        self.discard_old_readings();
        self.weight_request_tx.publish_immediate(request);
        loop {
            match self.weight_event_rx.next_message_pure().await {
                WeightEvents::RequestCompleted(completed) if completed == request => {
                    return Ok(());
                }
                WeightEvents::RequestFailed(error) if error == failure => {
                    return Err(error);
                }
                _ => {}
            }
        }
    }

    async fn get_weight(&mut self) -> Result<f32, WeighingError> {
        loop {
            match self.weight_event_rx.next_message_pure().await {
                WeightEvents::WeightUpdate(w) => {
                    return Ok(w);
                }
                WeightEvents::RequestFailed(e) => {
                    return Err(e);
                }
                _ => {}
            }
        }
    }
}

impl WeighingSystem for WeighingSystemOverChannel {
    type Error = WeighingError;

    async fn stabilize_measurements(&mut self) -> Result<(), Self::Error> {
        self.request(
            WeightRequest::Stabilisation,
            WeighingError::StabilisationFailed,
        )
        .await
    }

    async fn tare(&mut self) -> Result<(), Self::Error> {
        self.request(WeightRequest::Tare, WeighingError::TareFailed)
            .await
    }

    async fn calibrate(&mut self, calibration_mass: f32) -> Result<(), Self::Error> {
        self.request(
            WeightRequest::CalibrationAtMass(calibration_mass),
            WeighingError::CalibrationFailed,
        )
        .await
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, Self::Error> {
        self.discard_old_readings();
        self.weight_request_tx
            .publish_immediate(WeightRequest::Weight);
        self.get_weight().await
    }

    async fn get_reading(&mut self) -> Result<f32, Self::Error> {
        self.get_weight().await
    }

    fn discard_old_readings(&mut self) {
        while self.weight_event_rx.try_next_message().is_some() {}
    }
}
