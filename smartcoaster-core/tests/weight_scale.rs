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

//! UT-WGH: weight conversion and calibration. WGH-03, WGH-04.

mod common;

use common::{MemorySettings, catch_known_panic, run};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_core::weight::WeighingSystem;
use smartcoaster_core::weight::interface::AsyncStrainGaugeInterface;
use smartcoaster_core::weight::weight::{Error, WeightScale};
use smartcoaster_test_macros::req;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const TARE: SettingsAccessorId = SettingsAccessorId::WeighingSystemTareOffset;
const GRADIENT: SettingsAccessorId = SettingsAccessorId::WeighingSystemCalibrationGradient;
const BITS: SettingsAccessorId = SettingsAccessorId::WeighingSystemBitsToDiscard;

#[derive(Debug, PartialEq)]
struct OutOfReadings;

/// A strain gauge that gives the listed readings in turn, then fails.
#[derive(Clone, Default)]
struct ScriptedGauge(Rc<RefCell<VecDeque<i32>>>);

impl ScriptedGauge {
    fn add(&self, readings: impl IntoIterator<Item = i32>) {
        self.0.borrow_mut().extend(readings);
    }

    fn remaining(&self) -> usize {
        self.0.borrow().len()
    }
}

impl AsyncStrainGaugeInterface for ScriptedGauge {
    type Error = OutOfReadings;

    async fn initialize(&mut self) -> Result<(), OutOfReadings> {
        Ok(())
    }

    async fn get_next_reading(&mut self) -> Result<i32, OutOfReadings> {
        self.0.borrow_mut().pop_front().ok_or(OutOfReadings)
    }

    async fn power_down(&mut self) -> Result<(), OutOfReadings> {
        Ok(())
    }

    async fn power_up(&mut self) -> Result<(), OutOfReadings> {
        Ok(())
    }

    fn get_adc_bit_count(&self) -> usize {
        24
    }
}

fn calibration(tare: f32, gradient: f32, bits: u8) -> MemorySettings {
    MemorySettings::with(&[
        (TARE, SettingValue::Float(tare)),
        (GRADIENT, SettingValue::Float(gradient)),
        (BITS, SettingValue::SmallUInt(bits)),
    ])
}

fn scale<'a>(
    gauge: &ScriptedGauge,
    settings: &'a MemorySettings,
) -> WeightScale<ScriptedGauge, &'a MemorySettings> {
    run(WeightScale::new(gauge.clone(), settings)).unwrap()
}

/// 20 readings that alternate this far either side of a centre.
fn noisy(centre: i32, noise: i32) -> impl Iterator<Item = i32> {
    (0..20).map(move |i| {
        if i % 2 == 0 {
            centre + noise
        } else {
            centre - noise
        }
    })
}

#[test]
#[req("WGH-04")]
fn stored_calibration_converts_counts_to_grams() {
    let settings = calibration(100.0, 0.5, 2);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);
    gauge.add([800, 803, 804]);

    // 800 >> 2 = 200, less the tare of 100, at half a gram for each count
    assert_eq!(run(scale.get_instantaneous_weight_grams()).unwrap(), 50.0);
    // The two low bits are discarded, so 803 reads the same as 800 and 804 does not
    assert_eq!(run(scale.get_reading()).unwrap(), 50.0);
    assert_eq!(run(scale.get_reading()).unwrap(), 50.5);
}

#[test]
#[req("WGH-03")]
fn negative_load_gives_negative_weight() {
    let settings = calibration(100.0, 0.5, 2);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);
    gauge.add([-400]);

    assert_eq!(run(scale.get_reading()).unwrap(), -100.0);
}

#[test]
#[req("WGH-03")]
fn noise_sets_the_bits_to_discard() {
    let settings = MemorySettings::default();
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);
    assert!(!scale.is_stabilized());

    // Noise of 12 counts is between 3 and 4 bits. The calculation keeps the bits above the third
    gauge.add(noisy(1000, 12));
    run(scale.stabilize_measurements()).unwrap();

    assert!(scale.is_stabilized());
    assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(3)));
}

#[test]
#[req("WGH-03")]
fn bits_to_discard_never_go_down() {
    let settings = calibration(0.0, 1.0, 5);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);

    gauge.add(noisy(1000, 12));
    run(scale.stabilize_measurements()).unwrap();

    assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(5)));
}

#[test]
#[req("WGH-03")]
fn first_weight_measures_noise_when_nothing_is_stored() {
    let settings = MemorySettings::default();
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);

    gauge.add(noisy(1000, 12));
    gauge.add([1000, 1000]);
    run(scale.get_reading()).unwrap();
    assert_eq!(gauge.remaining(), 1);
    run(scale.get_reading()).unwrap();
    assert_eq!(gauge.remaining(), 0);
}

#[test]
#[req("WGH-04")]
fn calibration_is_saved_and_restored() {
    let settings = MemorySettings::default();
    let gauge = ScriptedGauge::default();
    let mut first = scale(&gauge, &settings);

    gauge.add(noisy(1000, 12));
    run(first.stabilize_measurements()).unwrap();
    // 800 >> 3 = 100 counts when empty, 8800 >> 3 = 1100 counts with 500 g
    gauge.add([800; 20]);
    run(first.tare()).unwrap();
    gauge.add([8800; 20]);
    run(first.calibrate(500.0)).unwrap();

    assert_eq!(settings.value(TARE), Some(SettingValue::Float(100.0)));
    assert_eq!(settings.value(GRADIENT), Some(SettingValue::Float(0.5)));

    // A new scale with the same settings stands for the coaster after a restart
    let mut restarted = scale(&gauge, &settings);
    assert!(restarted.is_stabilized());
    gauge.add([8800, 800, 4800]);
    assert_eq!(run(restarted.get_reading()).unwrap(), 500.0);
    assert_eq!(run(restarted.get_reading()).unwrap(), 0.0);
    assert_eq!(run(restarted.get_reading()).unwrap(), 250.0);
}

#[test]
#[req("WGH-05")]
fn gauge_error_is_passed_on() {
    let settings = calibration(0.0, 1.0, 1);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);
    let is_gauge_error =
        |r: Result<(), _>| matches!(r, Err(Error::StrainGaugeReadingError(OutOfReadings)));

    assert!(is_gauge_error(run(scale.get_reading()).map(|_| ())));
    assert!(is_gauge_error(run(scale.stabilize_measurements())));
    assert!(is_gauge_error(run(scale.tare())));
    assert!(is_gauge_error(run(scale.calibrate(500.0))));
    // A failed calibration leaves the stored values alone
    assert_eq!(settings.value(TARE), Some(SettingValue::Float(0.0)));
    assert_eq!(settings.value(GRADIENT), Some(SettingValue::Float(1.0)));
}

#[test]
#[should_panic(expected = "issue #40:")]
#[req("WGH-05")]
fn calibration_with_no_mass_is_an_error() {
    let settings = calibration(100.0, 0.5, 2);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);

    // 400 >> 2 = 100, the same as the tare
    gauge.add([400; 20]);
    let result = run(scale.calibrate(500.0));

    assert_eq!(gauge.remaining(), 0);
    assert_eq!(
        (result.is_err(), settings.value(GRADIENT)),
        (true, Some(SettingValue::Float(0.5))),
        "issue #40: calibration did not notice that there was no mass"
    );
}

#[test]
#[should_panic(expected = "issue #41:")]
#[req("WGH-03")]
fn readings_without_noise_discard_no_bits() {
    let settings = MemorySettings::default();
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);

    gauge.add([1000; 20]);
    // The bug is a subtraction that goes below zero. That is a panic here, and a wrong value in the released firmware
    let measure = || run(scale.stabilize_measurements()).unwrap();
    let result = catch_known_panic("attempt to subtract with overflow", measure);

    assert_eq!(gauge.remaining(), 0);
    assert!(
        result.is_some(),
        "issue #41: the number of bits to discard went below zero"
    );
    assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(0)));
}

#[test]
#[req("WGH-04")]
fn missing_or_wrong_calibration_is_the_default() {
    let wrong = SettingValue::UInt(7);
    for settings in [
        MemorySettings::default(),
        MemorySettings::with(&[(TARE, wrong), (GRADIENT, wrong), (BITS, wrong)]),
    ] {
        let gauge = ScriptedGauge::default();
        let mut scale = scale(&gauge, &settings);
        // The noise is measured first, because no number of bits is stored
        assert!(!scale.is_stabilized());
        gauge.add(noisy(1000, 12));
        gauge.add([1000]);
        // Not calibrated, so there is no weight for each count
        assert_eq!(run(scale.get_reading()).unwrap(), 0.0);
        assert_eq!(gauge.remaining(), 0);
    }
}
