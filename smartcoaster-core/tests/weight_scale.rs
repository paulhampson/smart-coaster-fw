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

use common::{MemorySettings, run};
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

fn values(tare: f32, gradient: f32, bits: u8) -> [Option<SettingValue>; 3] {
    [
        Some(SettingValue::Float(tare)),
        Some(SettingValue::Float(gradient)),
        Some(SettingValue::SmallUInt(bits)),
    ]
}

fn stored_values(settings: &MemorySettings) -> [Option<SettingValue>; 3] {
    [TARE, GRADIENT, BITS].map(|id| settings.value(id))
}

/// Gives a tare of 100, half a gram for each count, and 3 bits to discard.
fn calibrate_with_500_g(
    scale: &mut WeightScale<ScriptedGauge, &MemorySettings>,
    gauge: &ScriptedGauge,
) {
    gauge.add(noisy(1000, 12));
    run(scale.stabilize_measurements()).unwrap();
    // 800 >> 3 = 100 counts when empty, 8800 >> 3 = 1100 counts with 500 g
    gauge.add([800; 20]);
    run(scale.tare()).unwrap();
    gauge.add([8800; 20]);
    run(scale.calibrate(500.0)).unwrap();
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
fn calibration_replaces_the_bits_to_discard() {
    for stored in [1, 5, 20, 192, 253] {
        let settings = calibration(0.0, 1.0, stored);
        let gauge = ScriptedGauge::default();
        let mut scale = scale(&gauge, &settings);

        calibrate_with_500_g(&mut scale, &gauge);

        assert_eq!(stored_values(&settings), values(100.0, 0.5, 3), "{stored}");
        gauge.add([4800]);
        assert_eq!(run(scale.get_reading()).unwrap(), 250.0);
    }
}

#[test]
#[req("WGH-04", "WGH-05")]
fn the_old_calibration_is_used_until_the_new_one_is_complete() {
    let settings = calibration(200.0, 0.5, 2);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);
    let assert_old_calibration = |scale: &mut WeightScale<_, _>, step| {
        // 4800 >> 2 = 1200, less the tare of 200, at half a gram for each count
        gauge.add([4800]);
        assert_eq!(run(scale.get_reading()).unwrap(), 500.0, "after {step}");
        // If the power is lost now, this is what the coaster starts with
        assert_eq!(stored_values(&settings), values(200.0, 0.5, 2), "{step}");
    };

    gauge.add(noisy(1000, 12));
    run(scale.stabilize_measurements()).unwrap();
    assert_old_calibration(&mut scale, "the noise");
    gauge.add([800; 20]);
    run(scale.tare()).unwrap();
    assert_old_calibration(&mut scale, "the tare");
    gauge.add([800; 20]);
    assert!(run(scale.calibrate(500.0)).is_err());
    assert_old_calibration(&mut scale, "a calibration with no mass");
}

#[test]
#[req("WGH-03")]
fn a_scale_without_noise_works_after_a_restart() {
    let settings = calibration(1000.0, 0.5, 0);
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);

    // The noise is not measured again, because the calibration is only right for 0 bits
    gauge.add([1100]);
    assert_eq!(run(scale.get_reading()).unwrap(), 50.0);
    assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(0)));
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
#[req("WGH-05")]
fn calibration_with_no_mass_is_an_error() {
    // 400 >> 2 = 100, the same as the tare. A change of less than 100 counts is a scale that cannot tell 5 g
    for (reading, detected) in [
        (400, false),
        (404, false),
        (396, false),
        (796, false),
        (800, true),
        (4400, true),
    ] {
        let settings = calibration(100.0, 0.5, 2);
        let gauge = ScriptedGauge::default();
        let mut scale = scale(&gauge, &settings);

        gauge.add([reading; 20]);
        let result = run(scale.calibrate(500.0));

        assert_eq!(gauge.remaining(), 0);
        assert_eq!(result.is_ok(), detected, "with a reading of {reading}");
        if !detected {
            assert!(matches!(result, Err(Error::CalibrationMassNotDetected)));
            assert_eq!(stored_values(&settings), values(100.0, 0.5, 2));
        }
    }
}

#[test]
#[req("WGH-03")]
fn readings_without_noise_discard_no_bits() {
    let same = [1000; 20];
    let mut one_differs = same;
    one_differs[7] = 1001;
    let half_differ = core::array::from_fn(|i| 1000 + i as i32 % 2);
    for readings in [same, one_differs, half_differ] {
        let settings = MemorySettings::default();
        let gauge = ScriptedGauge::default();
        let mut scale = scale(&gauge, &settings);

        gauge.add(readings);
        run(scale.stabilize_measurements()).unwrap();

        assert_eq!(gauge.remaining(), 0);
        assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(0)));
    }
}

#[test]
#[req("WGH-02", "WGH-05")]
fn false_readings_do_not_spoil_a_calibration() {
    // As on a real coaster: about -398 000 when empty, 210 less for each gram, and now and then a reading of -1
    let with_false = |centre, false_readings: &[usize]| {
        let mut readings: Vec<i32> = noisy(centre, 70).collect();
        for position in false_readings {
            readings[*position] = -1;
        }
        readings
    };
    for false_readings in [&[0][..], &[7], &[19], &[3, 4, 12]] {
        for (loaded, detected) in [(-398_000 - 105_000, true), (-398_000, false)] {
            let settings = calibration(-3000.0, -0.6, 7);
            let gauge = ScriptedGauge::default();
            let mut scale = scale(&gauge, &settings);

            gauge.add(with_false(-398_000, false_readings));
            run(scale.stabilize_measurements()).unwrap();
            gauge.add(with_false(-398_000, &[]));
            run(scale.tare()).unwrap();
            gauge.add(with_false(loaded, false_readings));
            let result = run(scale.calibrate(500.0));

            assert_eq!(result.is_ok(), detected, "{false_readings:?}");
            if detected {
                assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(6)));
                gauge.add([loaded, -398_000]);
                for expected in [500.0, 0.0] {
                    let weight = run(scale.get_reading()).unwrap();
                    assert!((weight - expected).abs() < 1.0, "{weight} g");
                }
            } else {
                assert_eq!(stored_values(&settings), values(-3000.0, -0.6, 7));
            }
        }
    }
}

#[test]
#[req("WGH-03")]
fn some_bits_are_kept_however_large_the_noise() {
    let settings = MemorySettings::default();
    let gauge = ScriptedGauge::default();
    let mut scale = scale(&gauge, &settings);

    gauge.add(noisy(0, 0x7F_FFFF));
    run(scale.stabilize_measurements()).unwrap();

    let Some(SettingValue::SmallUInt(bits)) = settings.value(BITS) else {
        panic!("nothing is stored")
    };
    assert!((20..=23).contains(&bits), "{bits} bits");
}

#[test]
#[req("WGH-04")]
fn values_that_older_firmware_stored_by_mistake() {
    for (tare, gradient, bits, expected) in [
        // No noise was measured. Older firmware took 192 as 0, so the calibration is right
        (1000.0, 0.5, 192, 50.0),
        // Not usable, so the coaster is not calibrated
        (0.0, f32::INFINITY, 253, 0.0),
        (0.0, 0.5, 253, 0.0),
        (0.0, 0.5, 24, 0.0),
        (1000.0, f32::INFINITY, 0, 0.0),
        (1000.0, f32::NEG_INFINITY, 0, 0.0),
        (1000.0, f32::NAN, 0, 0.0),
        (f32::NAN, 0.5, 0, 0.0),
        // Calibrated on noise, with no mass
        (1000.0, 1500.0, 0, 0.0),
    ] {
        let settings = calibration(tare, gradient, bits);
        let gauge = ScriptedGauge::default();
        let mut scale = scale(&gauge, &settings);
        let name = format!("tare {tare}, gradient {gradient}, {bits} bits");

        gauge.add([1100]);
        assert_eq!(run(scale.get_reading()).unwrap(), expected, "{name}");
        // Nothing is stored until a calibration is complete. Otherwise, new bits could make the old gradient look usable
        gauge.add(noisy(1000, 12));
        run(scale.stabilize_measurements()).unwrap();
        gauge.add([800; 20]);
        run(scale.tare()).unwrap();
        assert_eq!(settings.value(BITS), Some(SettingValue::SmallUInt(bits)));
        calibrate_with_500_g(&mut scale, &gauge);
        assert_eq!(stored_values(&settings), values(100.0, 0.5, 3), "{name}");
    }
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
