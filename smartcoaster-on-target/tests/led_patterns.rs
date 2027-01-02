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

//! The colours that were sent to the LEDs, against the patterns in section 7 of the UI specification.

use smartcoaster_on_target::led_patterns::{Colour, LEDS, Pattern, Ring, parse_ring, turns};

const GREEN: Colour = [50, 168, 82];
/// What a real coaster sent for it at full brightness
const GREEN_RING: &str =
    "000902 000E02 034F0B 024F0A 000902 000E02 034F0B 024F0A 000902 000E02 034F0B 024F0A";

fn all(colour: [u8; 3]) -> Ring {
    [colour; LEDS]
}

#[test]
fn a_ring_is_read_from_the_reply() {
    let ring = parse_ring(GREEN_RING).unwrap();
    assert_eq!(ring[0], [0, 9, 2]);
    assert_eq!(ring[11], [2, 79, 10]);
    for wrong in ["", "000902", &GREEN_RING.replace("09", "0X")] {
        assert!(parse_ring(wrong).is_err(), "{wrong}");
    }
    assert!(parse_ring(&format!("{GREEN_RING} 000000")).is_err());
}

#[test]
fn a_rotating_pattern_has_its_colour_at_any_light() {
    let ring = parse_ring(GREEN_RING).unwrap();
    assert_eq!(Pattern::Rotating(GREEN).check(&[ring]), Ok(()));
    let amber = Pattern::Rotating([245, 203, 66]);
    assert!(amber.check(&[ring]).is_err());
    assert!(Pattern::Rotating([227, 54, 54]).check(&[ring]).is_err());

    // One step is allowed, and two are not. The full light is 2.7, 79.3 and 10.7
    let mut off = ring;
    off[2] = [3, 80, 11];
    assert_eq!(Pattern::Rotating(GREEN).check(&[off]), Ok(()));
    off[2] = [3, 81, 11];
    assert!(Pattern::Rotating(GREEN).check(&[off]).is_err());
    off[2] = [5, 79, 11];
    assert!(Pattern::Rotating(GREEN).check(&[off]).is_err());

    // Half of the LEDs are always fully lit, and some are not
    assert!(Pattern::Rotating(GREEN).check(&[all([0, 9, 1])]).is_err());
    assert!(Pattern::Rotating(GREEN).check(&[all([3, 79, 11])]).is_err());
}

#[test]
fn a_steady_pattern_does_not_change() {
    let red = Pattern::Steady([255, 0, 0]);
    assert_eq!(red.check(&[all([255, 0, 0]), all([254, 0, 0])]), Ok(()));
    assert!(red.check(&[all([255, 0, 0]), all([253, 0, 0])]).is_err());
    let mut ring = all([255, 0, 0]);
    ring[7] = [0, 0, 0];
    assert!(red.check(&[ring]).is_err());
}

#[test]
fn a_pulse_goes_from_dark_to_full_on_all_leds() {
    let red = Pattern::Pulsing([255, 0, 0]);
    let light = |levels: &[u8]| -> Vec<Ring> { levels.iter().map(|r| all([*r, 0, 0])).collect() };
    assert_eq!(red.check(&light(&[0, 40, 240, 30])), Ok(()));
    assert!(red.check(&light(&[250, 251, 252])).is_err(), "steady");
    assert!(red.check(&light(&[0, 1, 2])).is_err(), "dark");
    let mut rings = light(&[0, 40, 240, 30]);
    rings[1][5] = [60, 0, 0];
    assert!(red.check(&rings).is_err(), "not all alike");
    rings[1] = all([40, 5, 0]);
    assert!(red.check(&rings).is_err(), "another colour");
}

#[test]
fn a_rainbow_has_pure_colours_that_differ() {
    let mut ring = all([255, 20, 0]);
    ring[3] = [0, 255, 9];
    ring[4] = [90, 0, 255];
    assert_eq!(Pattern::Rainbow.check(&[ring]), Ok(()));
    assert!(Pattern::Rainbow.check(&[all([255, 20, 0])]).is_err());
    ring[0] = [200, 0, 0];
    assert!(Pattern::Rainbow.check(&[ring]).is_err(), "not full");
    ring[0] = [255, 20, 20];
    assert!(Pattern::Rainbow.check(&[ring]).is_err(), "not pure");
}

#[test]
fn test_mode_lights_one_led_at_a_time() {
    let one = |led: usize| {
        let mut ring = all([0, 0, 0]);
        ring[led] = [255, 0, 0];
        ring
    };
    assert_eq!(Pattern::OneAtATime.check(&[one(2), one(3)]), Ok(()));
    assert!(Pattern::OneAtATime.check(&[one(2), one(2)]).is_err());
    assert!(
        Pattern::OneAtATime
            .check(&[one(2), all([0, 0, 0])])
            .is_err()
    );
    let mut two = one(3);
    two[9] = [0, 0, 255];
    assert!(Pattern::OneAtATime.check(&[one(2), two]).is_err());
}

#[test]
fn nothing_seen_is_not_a_pattern() {
    assert!(Pattern::Steady([255, 0, 0]).check(&[]).is_err());
}

#[test]
fn a_faster_pattern_has_more_turns() {
    // Each LED goes up and down once in `period` rings
    let rings = |period: usize| -> Vec<Ring> {
        let ring = |i: usize| {
            all(if i % period < period / 2 {
                [0, 2, 0]
            } else {
                [3, 79, 11]
            })
        };
        (0..240).map(ring).collect()
    };
    assert_eq!(turns(&rings(80), GREEN), 5 * LEDS);
    assert_eq!(turns(&rings(40), GREEN), 11 * LEDS);
}
