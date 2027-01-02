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

//! Compares the colours that were sent to the LEDs with the patterns in section 7 of the UI specification. The LED
//! brightness must be at its highest.

pub const LEDS: usize = 12;

/// Red, green and blue, as the UI specification gives them
pub type Colour = [u8; 3];

/// What was sent to each LED
pub type Ring = [[u8; 3]; LEDS];

/// Reads the reply to `led get`.
pub fn parse_ring(reply: &str) -> Result<Ring, String> {
    let wrong = || format!("these are not the colours of {LEDS} LEDs: {reply}");
    let led = |text: &str| {
        let value = u32::from_str_radix(text, 16).ok()?;
        let [_, r, g, b] = value.to_be_bytes();
        (text.len() == 6).then_some([r, g, b])
    };
    let ring: Option<Vec<_>> = reply.split(' ').map(led).collect();
    ring.and_then(|ring| ring.try_into().ok()).ok_or_else(wrong)
}

/// What an LED is sent for a colour. Light is not in proportion to how bright something looks (DR-0055).
fn full_light(colour: Colour) -> [f64; 3] {
    colour.map(|part| (f64::from(part) / 255.0).powf(2.8) * 255.0)
}

/// The smallest and largest part of the full light that could give this, if each value may be one step off. Gives
/// nothing if it is another colour, or more than the full light.
fn share(led: [u8; 3], colour: Colour) -> Option<(f64, f64)> {
    const STEP: f64 = 1.0;
    let (mut least, mut most) = (0.0_f64, 1.0_f64);
    for (sent, full) in led.into_iter().zip(full_light(colour)) {
        let sent = f64::from(sent);
        if full < 0.01 {
            if sent > STEP {
                return None;
            }
            continue;
        }
        least = least.max((sent - STEP) / full);
        most = most.min((sent + STEP) / full);
    }
    (least <= most).then_some((least, most))
}

#[derive(Clone, Copy, Debug)]
pub enum Pattern {
    /// All LEDs have this colour
    Steady(Colour),
    /// All LEDs go from dark to full and back together
    Pulsing(Colour),
    /// Half of the LEDs are at full light, and the others fade
    Rotating(Colour),
    /// Pure colours that differ round the ring
    Rainbow,
    /// Test mode
    OneAtATime,
}

impl Pattern {
    /// Fails if any of these, taken one after the other, does not belong to the pattern.
    pub fn check(self, rings: &[Ring]) -> Result<(), String> {
        let wrong = |ring: &Ring| {
            let leds = ring.map(|[r, g, b]| format!("{r:02X}{g:02X}{b:02X}"));
            format!("the LEDs do not show {self:?}: {}", leds.join(" "))
        };
        if let Some(ring) = rings.iter().find(|ring| !self.fits(ring)) {
            return Err(wrong(ring));
        }
        match (self.is_whole(rings), rings.first()) {
            (true, Some(_)) => Ok(()),
            (_, Some(ring)) => Err(format!("{} and do not change as they must", wrong(ring))),
            _ => Err("the LEDs were not looked at".into()),
        }
    }

    fn fits(self, ring: &Ring) -> bool {
        const FULL: u8 = 254;
        let shares =
            |colour| -> Option<Vec<_>> { ring.iter().map(|led| share(*led, colour)).collect() };
        match self {
            Self::Steady(colour) => {
                shares(colour).is_some_and(|shares| shares.iter().all(|(_, most)| *most >= 1.0))
            }
            Self::Pulsing(colour) => shares(colour).is_some_and(|shares| {
                let least = shares.iter().map(|share| share.0).fold(0.0, f64::max);
                let most = shares.iter().map(|share| share.1).fold(1.0, f64::min);
                least <= most
            }),
            Self::Rotating(colour) => shares(colour).is_some_and(|shares| {
                let full = shares.iter().filter(|(_, most)| *most >= 1.0);
                let faded = shares.iter().filter(|(least, _)| *least < 0.5);
                full.count() >= LEDS / 2 && faded.count() > 0
            }),
            Self::Rainbow => {
                let is_pure = |led: &[u8; 3]| {
                    let (most, least) = (led.iter().max(), led.iter().min());
                    most.is_some_and(|most| *most >= FULL) && least.is_some_and(|least| *least <= 1)
                };
                ring.iter().all(is_pure) && ring.iter().any(|led| *led != ring[0])
            }
            Self::OneAtATime => {
                let mut lit = ring.iter().filter(|led| **led != [0; 3]);
                let (one, other) = (lit.next(), lit.next());
                other.is_none()
                    && one.is_some_and(|led| {
                        let parts = led.iter().filter(|part| **part > 0).count();
                        parts == 1 && led.iter().any(|part| *part >= FULL)
                    })
            }
        }
    }

    /// Whether the pattern changes from one ring to the next as it must.
    fn is_whole(self, rings: &[Ring]) -> bool {
        match self {
            Self::Steady(_) | Self::Rotating(_) | Self::Rainbow => true,
            Self::Pulsing(colour) => {
                let shares = || rings.iter().filter_map(|ring| share(ring[0], colour));
                shares().any(|(least, _)| least > 0.7) && shares().any(|(_, most)| most < 0.05)
            }
            Self::OneAtATime => {
                let lit = |ring: &Ring| ring.iter().position(|led| *led != [0; 3]);
                rings.iter().any(|ring| lit(ring) != lit(&rings[0]))
            }
        }
    }
}

/// How many times the LEDs went from below half of the full light to above it, or back.
pub fn turns(rings: &[Ring], colour: Colour) -> usize {
    let full = full_light(colour);
    let strongest = if full[0] > full[1] { 0 } else { 1 };
    let is_bright =
        |ring: &Ring, led: usize| f64::from(ring[led][strongest]) > full[strongest] / 2.0;
    let change = |pair: &[Ring]| {
        let changed = |led: &usize| is_bright(&pair[0], *led) != is_bright(&pair[1], *led);
        (0..LEDS).filter(changed).count()
    };
    rings.windows(2).map(change).sum()
}
