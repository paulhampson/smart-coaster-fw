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

use crate::logging::{Debug2Format, debug, trace, warn};
use crate::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use crate::weight::WeighingSystem;
use crate::weight::interface::AsyncStrainGaugeInterface;
use heapless::Vec;
use micromath::F32Ext;
use micromath::statistics::{Mean, StdDev};

const STABILISATION_MEASUREMENTS: usize = 20;

/// The drink monitor looks for changes of 10 g, so it cannot use a scale with larger steps than this.
const MAX_GRAMS_PER_STEP: f32 = 5.0;

#[derive(Debug)]
pub enum Error<StrainGaugeE> {
    StrainGaugeReadingError(StrainGaugeE),
    /// The reading changed too little for the calibration mass, or not at all
    CalibrationMassNotDetected,
}

type Readings = Vec<f32, STABILISATION_MEASUREMENTS>;

/// Removes readings that are far from the others. The converter now and then gives one that is quite wrong, such as -1.
///
/// Far is more than 8 times the usual distance from the middle reading, and more than 8 steps.
fn remove_false_readings(readings: &mut Readings) {
    let middle = upper_median(readings.clone());
    let distances = readings.iter().map(|reading| (reading - middle).abs());
    let limit = 8.0 * upper_median(distances.collect()).max(1.0);
    readings.retain(|reading| (reading - middle).abs() <= limit);
}

fn upper_median(mut values: Readings) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    values[values.len() / 2]
}

/// What turns a reading into grams. The tare and the gradient are in steps of the lowest bit that is kept, so the three
/// values are only right together.
#[derive(Clone, Copy)]
struct Calibration {
    tare_offset: f32,
    /// Grams for each step, or 0 if the scale is not calibrated
    gradient: f32,
    bits_to_discard: usize,
}

impl Calibration {
    const NONE: Self = Self {
        tare_offset: 0.0,
        gradient: 0.0,
        bits_to_discard: 0,
    };

    fn is_usable(&self, adc_bit_count: usize) -> bool {
        self.bits_to_discard < adc_bit_count
            && self.tare_offset.is_finite()
            && self.gradient.is_finite()
            && self.gradient.abs() <= MAX_GRAMS_PER_STEP
    }
}

pub struct WeightScale<StrainGauge, SA>
where
    SA: SettingsAccessor,
{
    strain_gauge: StrainGauge,
    calibration: Calibration,
    /// What a calibration has measured so far. It replaces `calibration` only when all of it has been measured.
    new_calibration: Calibration,
    is_stabilized: bool,
    settings: SA,
}

impl<StrainGauge, StrainGaugeE, SA> WeightScale<StrainGauge, SA>
where
    StrainGauge: AsyncStrainGaugeInterface<Error = StrainGaugeE>,
    SA: SettingsAccessor,
{
    pub async fn new(
        mut strain_gauge: StrainGauge,
        settings: SA,
    ) -> Result<Self, Error<StrainGaugeE>> {
        strain_gauge
            .initialize()
            .await
            .map_err(Error::StrainGaugeReadingError)?;

        let mut s = Self {
            strain_gauge,
            calibration: Calibration::NONE,
            new_calibration: Calibration::NONE,
            is_stabilized: false,
            settings,
        };

        (s.calibration, s.is_stabilized) = s.get_stored_calibration().await;
        s.new_calibration = s.calibration;

        debug!(
            "Loaded calibration: tare = {}, gradient = {}, bits to discard = {}",
            s.calibration.tare_offset, s.calibration.gradient, s.calibration.bits_to_discard
        );

        Ok(s)
    }

    /// Also gives whether the noise has been measured.
    async fn get_stored_calibration(&self) -> (Calibration, bool) {
        let tare_offset: f32 = if let Some(result) = self
            .settings
            .get_setting(SettingsAccessorId::WeighingSystemTareOffset)
            .await
        {
            match result {
                SettingValue::Float(v) => v,
                _ => {
                    warn!("Unable to get stored gradient");
                    0.0
                }
            }
        } else {
            warn!("Unable to get stored gradient");
            0.0
        };

        let gradient: f32 = if let Some(result) = self
            .settings
            .get_setting(SettingsAccessorId::WeighingSystemCalibrationGradient)
            .await
        {
            match result {
                SettingValue::Float(v) => v,
                _ => {
                    warn!("Unable to get stored tare");
                    0.0
                }
            }
        } else {
            warn!("Unable to get stored tare");
            0.0
        };

        let stored_bits: Option<u8> = if let Some(result) = self
            .settings
            .get_setting(SettingsAccessorId::WeighingSystemBitsToDiscard)
            .await
        {
            match result {
                SettingValue::SmallUInt(v) => Some(v),
                _ => {
                    warn!("Unable to get bits to discard settings_menu");
                    None
                }
            }
        } else {
            warn!("Unable to get bits to discard settings_menu");
            None
        };

        // Older firmware stored numbers such as 192 when there was almost no noise. It used only the lowest 5 bits of them,
        // as a shift does, so the tare and the gradient were measured that way.
        let bits_to_discard = (stored_bits.unwrap_or(0) % 32) as usize;
        let mut calibration = Calibration {
            tare_offset,
            gradient,
            bits_to_discard,
        };
        if !calibration.is_usable(self.strain_gauge.get_adc_bit_count()) {
            warn!("The stored calibration cannot be used");
            calibration = Calibration::NONE;
        }
        (calibration, stored_bits.is_some())
    }

    async fn get_filtered_raw_reading(
        &mut self,
        bits_to_discard: usize,
    ) -> Result<f32, Error<StrainGaugeE>> {
        let reading = self
            .strain_gauge
            .get_next_reading()
            .await
            .map_err(Error::StrainGaugeReadingError)?;

        Ok((reading >> bits_to_discard) as f32)
    }

    /// The average of 20 readings, leaving out false ones, without the bits that a new calibration discards.
    async fn get_mean_for_calibration(&mut self) -> Result<f32, Error<StrainGaugeE>> {
        let mut measurement_buffer = Readings::new();

        for _ in 0..STABILISATION_MEASUREMENTS {
            let reading = self
                .get_filtered_raw_reading(self.new_calibration.bits_to_discard)
                .await?;
            measurement_buffer
                .push(reading)
                .expect("Too many readings taken by calibration function");
        }
        remove_false_readings(&mut measurement_buffer);
        Ok(measurement_buffer.into_iter().mean())
    }

    /// Takes readings and gives the number of low-order bits that hold only noise.
    async fn measure_noise_bits(&mut self) -> Result<usize, Error<StrainGaugeE>> {
        let mut measurement_buffer = Readings::new();

        for _ in 0..STABILISATION_MEASUREMENTS {
            let reading = self
                .strain_gauge
                .get_next_reading()
                .await
                .map_err(Error::StrainGaugeReadingError)? as f32;
            measurement_buffer
                .push(reading)
                .expect("Too many readings taken by stabilization function");
        }

        remove_false_readings(&mut measurement_buffer);
        let standard_deviation = measurement_buffer.as_slice().stddev();

        let adc_bit_count = self.strain_gauge.get_adc_bit_count();
        let full_scale_range = (1 << adc_bit_count) as f32;
        let bits_above_noise =
            F32Ext::ceil(F32Ext::log2(full_scale_range / standard_deviation)) as usize;
        // With almost no noise there are more bits above it than the converter has
        let bits_to_discard = adc_bit_count
            .saturating_sub(bits_above_noise)
            .min(adc_bit_count - 1);
        debug!(
            "Noise measurement gives {} bits to discard",
            bits_to_discard
        );
        Ok(bits_to_discard)
    }

    /// For a scale that has no number of bits yet.
    async fn use_noise_bits(&mut self, bits_to_discard: usize) {
        self.calibration.bits_to_discard = bits_to_discard;
        self.is_stabilized = true;
        self.save_bits_to_discard(bits_to_discard).await;
    }

    async fn save_tare(&mut self, tare: f32) {
        let _ = self
            .settings
            .save_setting(
                SettingsAccessorId::WeighingSystemTareOffset,
                SettingValue::Float(tare),
            )
            .await
            .map_err(|e| warn!("Unable store tare offset: {}", Debug2Format(&e)));
    }

    async fn save_calibration_gradient(&mut self, gradient: f32) {
        let _ = self
            .settings
            .save_setting(
                SettingsAccessorId::WeighingSystemCalibrationGradient,
                SettingValue::Float(gradient),
            )
            .await
            .map_err(|e| warn!("Unable store calibration gradient: {}", Debug2Format(&e)));
    }

    async fn save_bits_to_discard(&mut self, bits_to_discard: usize) {
        let _ = self
            .settings
            .save_setting(
                SettingsAccessorId::WeighingSystemBitsToDiscard,
                SettingValue::SmallUInt(bits_to_discard as u8),
            )
            .await
            .map_err(|e| warn!("Unable store bits to discard: {}", Debug2Format(&e)));
    }

    pub fn is_stabilized(&self) -> bool {
        self.is_stabilized
    }
}
impl<StrainGauge, StrainGaugeE, SA> WeighingSystem for WeightScale<StrainGauge, SA>
where
    StrainGauge: AsyncStrainGaugeInterface<Error = StrainGaugeE>,
    SA: SettingsAccessor,
{
    type Error = Error<StrainGaugeE>;

    /// Begins a new calibration by measuring the noise. What is measured is used and stored by `calibrate`, unless the
    /// noise was never measured before.
    async fn stabilize_measurements(&mut self) -> Result<(), Error<StrainGaugeE>> {
        self.new_calibration = self.calibration;
        let bits_to_discard = self.measure_noise_bits().await?;
        self.new_calibration.bits_to_discard = bits_to_discard;
        if !self.is_stabilized {
            self.use_noise_bits(bits_to_discard).await;
        }
        Ok(())
    }

    /// Measures the empty scale for a new calibration.
    async fn tare(&mut self) -> Result<(), Error<StrainGaugeE>> {
        self.new_calibration.tare_offset = self.get_mean_for_calibration().await?;
        trace!("Tare offset = {} ", self.new_calibration.tare_offset);
        Ok(())
    }

    /// Measures the mass, then uses and stores the new calibration. If that fails, the old one is kept.
    async fn calibrate(&mut self, calibration_mass: f32) -> Result<(), Error<StrainGaugeE>> {
        let tared_mean_measurement =
            self.get_mean_for_calibration().await? - self.new_calibration.tare_offset;
        self.new_calibration.gradient = calibration_mass / tared_mean_measurement;
        trace!(
            "Calibration mass per count = {}",
            self.new_calibration.gradient
        );
        if !self
            .new_calibration
            .is_usable(self.strain_gauge.get_adc_bit_count())
        {
            warn!("The calibration mass was not detected");
            self.new_calibration = self.calibration;
            return Err(Error::CalibrationMassNotDetected);
        }

        self.calibration = self.new_calibration;
        self.is_stabilized = true;
        self.save_bits_to_discard(self.calibration.bits_to_discard)
            .await;
        self.save_tare(self.calibration.tare_offset).await;
        self.save_calibration_gradient(self.calibration.gradient)
            .await;
        Ok(())
    }

    async fn get_instantaneous_weight_grams(&mut self) -> Result<f32, Error<StrainGaugeE>> {
        if !self.is_stabilized() {
            let bits_to_discard = self.measure_noise_bits().await?;
            self.use_noise_bits(bits_to_discard).await;
        }
        let reading = self
            .get_filtered_raw_reading(self.calibration.bits_to_discard)
            .await?;
        trace!("Reading = {}", reading);
        let tared_reading = reading - self.calibration.tare_offset;
        trace!("Tared reading = {}", tared_reading);
        Ok(tared_reading * self.calibration.gradient)
    }

    async fn get_reading(&mut self) -> Result<f32, Self::Error> {
        self.get_instantaneous_weight_grams().await
    }
}
