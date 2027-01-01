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
//! UT-BUS: protection against a display or clock chip that does not answer.

use core::convert::Infallible;
use ds323x::interface::I2cInterface;
use ds323x::{DateTimeAccess, Ds323x, Error, NaiveDate, NaiveDateTime, ic};
use embassy_time::{Duration, Instant, MockDriver};
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};
use embedded_hal::i2c::{
    Error as _, ErrorKind, ErrorType as I2cErrorType, NoAcknowledgeSource, Operation,
};
use embedded_hal_02::blocking::i2c::Write;
use embedded_hal_async::i2c::I2c;
use sh1106::{Builder, prelude::*};
use smartcoaster_shared_utils::bootloader_screens::{
    BootloaderStatusMessage, draw_bootloader_screen,
};
use smartcoaster_shared_utils::i2c_bus::{
    CLOCK_TRANSFER_LIMIT, DISPLAY_FREQUENCY_HZ, DISPLAY_WRITE_LIMIT, DataLine, TimeLimited,
    TransferError, free_data_line,
};
use smartcoaster_test_macros::req;
use std::cell::RefCell;
use std::future::poll_fn;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard};
use std::task::Poll;

const DISPLAY_ADDRESS: u8 = 0x3C;

/// The two lines, and a display that holds the data line until it has seen some clock pulses.
#[derive(Default)]
struct Lines {
    data_driven_low: bool,
    clock_driven_low: bool,
    clock_stuck: bool,
    /// Falling clock edges before the display lets go. `None` is never.
    pulses_to_release: Option<u32>,
    pulses: u32,
    stops: u32,
}

impl Lines {
    fn data(&self) -> bool {
        let held = self.pulses_to_release.is_none_or(|n| self.pulses < n);
        !self.data_driven_low && !held
    }

    fn clock(&self) -> bool {
        !self.clock_driven_low && !self.clock_stuck
    }
}

#[derive(Clone, Copy)]
enum Line {
    Data,
    Clock,
}

/// An open-drain pin: high lets go of the line.
struct Pin(Rc<RefCell<Lines>>, Line);

impl ErrorType for Pin {
    type Error = Infallible;
}

impl InputPin for Pin {
    fn is_high(&mut self) -> Result<bool, Infallible> {
        let lines = self.0.borrow();
        Ok(match self.1 {
            Line::Data => lines.data(),
            Line::Clock => lines.clock(),
        })
    }

    fn is_low(&mut self) -> Result<bool, Infallible> {
        self.is_high().map(|high| !high)
    }
}

impl Pin {
    fn drive(&mut self, low: bool) {
        let mut lines = self.0.borrow_mut();
        let (data, clock) = (lines.data(), lines.clock());
        match self.1 {
            Line::Data => lines.data_driven_low = low,
            Line::Clock => lines.clock_driven_low = low,
        }
        if clock && !lines.clock() {
            lines.pulses += 1;
        }
        // Data rises while the clock is high: a stop condition
        if clock && lines.clock() && !data && lines.data() {
            lines.stops += 1;
        }
    }
}

impl OutputPin for Pin {
    fn set_low(&mut self) -> Result<(), Infallible> {
        self.drive(true);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Infallible> {
        self.drive(false);
        Ok(())
    }
}

struct NoDelay;

impl DelayNs for NoDelay {
    fn delay_ns(&mut self, _: u32) {}
}

fn free(lines: Lines) -> (DataLine, Rc<RefCell<Lines>>) {
    let lines = Rc::new(RefCell::new(lines));
    let mut sda = Pin(lines.clone(), Line::Data);
    let mut scl = Pin(lines.clone(), Line::Clock);
    let result = free_data_line(&mut sda, &mut scl, &mut NoDelay);
    (result, lines)
}

fn assert_let_go(lines: &Lines) {
    assert!(!lines.data_driven_low, "the data line is let go");
    assert!(!lines.clock_driven_low, "the clock line is let go");
}

#[test]
#[req("BOOT-11")]
fn a_held_data_line_is_freed_with_no_more_pulses_than_needed() {
    for needed in 1..=9 {
        let (result, lines) = free(Lines {
            pulses_to_release: Some(needed),
            ..Default::default()
        });
        let lines = lines.borrow();
        assert_eq!(result, DataLine::Freed, "held for {needed} pulses");
        assert_eq!(lines.pulses, needed);
        assert_eq!(lines.stops, 1, "held for {needed} pulses");
        assert_let_go(&lines);
    }
}

#[test]
#[req("BOOT-11")]
fn a_free_data_line_gets_no_pulses() {
    let (result, lines) = free(Lines {
        pulses_to_release: Some(0),
        ..Default::default()
    });
    let lines = lines.borrow();
    assert_eq!(result, DataLine::Free);
    assert_eq!((lines.pulses, lines.stops), (0, 0));
    assert_let_go(&lines);
}

#[test]
#[req("BOOT-11")]
fn a_data_line_that_is_never_let_go_is_reported_after_nine_pulses() {
    let (result, lines) = free(Lines::default());
    let lines = lines.borrow();
    assert_eq!(result, DataLine::Held);
    assert_eq!(lines.pulses, 9);
    assert_let_go(&lines);
}

#[test]
#[req("BOOT-11")]
fn a_held_clock_line_is_reported() {
    for pulses_to_release in [Some(0), None] {
        let (result, lines) = free(Lines {
            clock_stuck: true,
            pulses_to_release,
            ..Default::default()
        });
        assert_eq!(result, DataLine::Held);
        assert_let_go(&lines.borrow());
    }
}

/// All tests share one clock, so those that use it take turns.
fn clock() -> MutexGuard<'static, ()> {
    static CLOCK: Mutex<()> = Mutex::new(());
    CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// As the application and the bootloader set it up
fn on_display_bus<B>(bus: B) -> TimeLimited<B> {
    TimeLimited {
        bus,
        limit: DISPLAY_WRITE_LIMIT,
    }
}

const NO_ANSWER: ErrorKind = ErrorKind::NoAcknowledge(NoAcknowledgeSource::Address);

/// An I2C driver whose transfers take a set time, or never finish. The clock moves each time that it is asked.
struct Bus {
    transfer_time: Option<Duration>,
    result: Result<(), ErrorKind>,
    written: Vec<(u8, Vec<u8>)>,
    /// What a read gives
    to_read: Vec<u8>,
}

impl Bus {
    fn new(transfer_time: Option<Duration>) -> Self {
        Self {
            transfer_time,
            result: Ok(()),
            written: Vec::new(),
            to_read: Vec::new(),
        }
    }
}

impl I2cErrorType for Bus {
    type Error = ErrorKind;
}

impl I2c for Bus {
    async fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        let start = Instant::now();
        poll_fn(|_| {
            if self
                .transfer_time
                .is_some_and(|time| start.elapsed() >= time)
            {
                return Poll::Ready(());
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the transfer is still waiting after 10 s"
            );
            MockDriver::get().advance(Duration::from_micros(100));
            Poll::Pending
        })
        .await;
        for operation in operations {
            match operation {
                Operation::Write(bytes) => self.written.push((address, bytes.to_vec())),
                Operation::Read(buffer) => buffer.copy_from_slice(&self.to_read),
            }
        }
        self.result
    }
}

#[test]
#[req("BOOT-11")]
fn a_write_that_never_finishes_is_given_up() {
    let _clock = clock();
    let mut bus = on_display_bus(Bus::new(None));
    let start = Instant::now();
    assert_eq!(
        bus.write(DISPLAY_ADDRESS, &[0]),
        Err(TransferError::TimedOut)
    );
    let taken = start.elapsed();
    assert!(taken >= DISPLAY_WRITE_LIMIT, "given up after {taken}");
    assert!(
        taken <= DISPLAY_WRITE_LIMIT + Duration::from_millis(1),
        "{taken}"
    );

    // The bus works again
    bus.bus.transfer_time = Some(Duration::from_millis(1));
    assert_eq!(bus.write(DISPLAY_ADDRESS, &[1]), Ok(()));
}

#[test]
#[req("BOOT-11")]
fn the_longest_write_is_not_given_up() {
    let _clock = clock();
    // The address, a control byte and 128 columns, each of 9 bits at 100 kHz
    let longest = Duration::from_micros(130 * 9 * 10);
    let data = [0x55; 129];
    // Other tasks can make it take three times as long
    for time in [longest, longest * 3] {
        let mut bus = on_display_bus(Bus::new(Some(time)));
        assert_eq!(bus.write(DISPLAY_ADDRESS, &data), Ok(()));
        assert_eq!(bus.bus.written, [(DISPLAY_ADDRESS, data.to_vec())]);
    }
}

#[test]
#[req("BOOT-11")]
fn an_error_from_the_bus_is_passed_on() {
    let _clock = clock();
    let mut bus = on_display_bus(Bus::new(Some(Duration::from_millis(1))));
    bus.bus.result = Err(NO_ANSWER);
    assert_eq!(
        bus.write(DISPLAY_ADDRESS, &[0]),
        Err(TransferError::Bus(NO_ANSWER))
    );
}

#[test]
#[req("BOOT-11")]
fn the_display_driver_carries_on_when_no_write_finishes() {
    let _clock = clock();
    let start = Instant::now();
    let mut display: GraphicsMode<_> = Builder::new()
        .connect_i2c(on_display_bus(Bus::new(None)))
        .into();
    assert!(display.init().is_err());
    assert!(display.flush().is_err());
    assert!(display.set_contrast(255).is_err());
    draw_bootloader_screen(&mut display, &BootloaderStatusMessage::StartingApplication).unwrap();
    assert!(display.flush().is_err());
    // Each of the four stops at its first write
    let taken = start.elapsed();
    assert!(taken < DISPLAY_WRITE_LIMIT * 5, "{taken}");
}

/// As the application sets it up
fn clock_chip(bus: Bus) -> Ds323x<I2cInterface<TimeLimited<Bus>>, ic::DS3231> {
    Ds323x::new_ds3231(TimeLimited {
        bus,
        limit: CLOCK_TRANSFER_LIMIT,
    })
}

fn nine_thirty() -> NaiveDateTime {
    let date = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
    date.and_hms_opt(9, 30, 15).unwrap()
}

/// The chip's registers at that time, a Saturday
const NINE_THIRTY: [u8; 7] = [0x15, 0x30, 0x09, 7, 0x02, 0x01, 0x27];

const CLOCK_ADDRESS: u8 = 0x68;

/// How long it takes to read the date and time: two addresses, a register and 7 values, each of 9 bits at 100 kHz
const LONGEST_CLOCK_TRANSFER: Duration = Duration::from_micros(10 * 9 * 10);

#[test]
#[req("BOOT-11")]
fn a_clock_transfer_that_never_finishes_is_given_up() {
    let _clock = clock();
    let assert_given_up = |what, transfer: &mut dyn FnMut() -> bool| {
        let start = Instant::now();
        assert!(transfer(), "{what}: no time-out");
        let taken = start.elapsed();
        assert!(taken >= CLOCK_TRANSFER_LIMIT, "{what}: {taken}");
        assert!(
            taken <= CLOCK_TRANSFER_LIMIT + Duration::from_millis(1),
            "{what}: {taken}"
        );
    };
    let timed_out = |error| matches!(error, Err(Error::Comm(TransferError::TimedOut)));
    let mut chip = clock_chip(Bus::new(None));
    assert_given_up("set-up", &mut || {
        timed_out(chip.use_int_sqw_output_as_interrupt())
    });
    assert_given_up("reading", &mut || timed_out(chip.datetime().map(|_| ())));
    assert_given_up("setting", &mut || {
        timed_out(chip.set_datetime(&nine_thirty()))
    });

    // The bus works again
    let mut bus = chip.destroy_ds3231().bus;
    bus.transfer_time = Some(LONGEST_CLOCK_TRANSFER);
    bus.to_read = NINE_THIRTY.to_vec();
    assert_eq!(clock_chip(bus).datetime().unwrap(), nine_thirty());
}

#[test]
#[req("BOOT-11")]
fn a_slow_clock_transfer_is_not_given_up() {
    let _clock = clock();
    for time in [LONGEST_CLOCK_TRANSFER, LONGEST_CLOCK_TRANSFER * 2] {
        let mut bus = Bus::new(Some(time));
        bus.to_read = NINE_THIRTY.to_vec();
        let mut chip = clock_chip(bus);
        assert_eq!(chip.datetime().unwrap(), nine_thirty());
        chip.set_datetime(&nine_thirty()).unwrap();
        let mut set = vec![0];
        set.extend(NINE_THIRTY);
        let written = chip.destroy_ds3231().bus.written;
        assert_eq!(written, [(CLOCK_ADDRESS, vec![0]), (CLOCK_ADDRESS, set)]);
    }
}

#[test]
#[req("BOOT-11")]
fn an_error_from_the_clock_bus_is_passed_on() {
    let _clock = clock();
    let mut bus = Bus::new(Some(Duration::from_millis(1)));
    bus.to_read = NINE_THIRTY.to_vec();
    bus.result = Err(NO_ANSWER);
    let Err(Error::Comm(error)) = clock_chip(bus).datetime() else {
        panic!("the error is lost");
    };
    assert_eq!(error, TransferError::Bus(NO_ANSWER));
    assert_eq!(error.kind(), NO_ANSWER);
}

#[test]
#[req("DSP-18")]
fn one_screen_fits_into_the_time_between_redraws() {
    let _clock = clock();
    // The display manager leaves this much time between two redraws
    const BETWEEN_REDRAWS: Duration = Duration::from_millis(33);

    let sent = Rc::new(RefCell::new(0));
    let bus = BitCounter(sent.clone());
    let mut display: GraphicsMode<_> = Builder::new().connect_i2c(on_display_bus(bus)).into();
    display.flush().unwrap();
    let bits = *sent.borrow();
    assert!(bits > 128 * 64, "only {bits} bits sent");
    let time = Duration::from_micros(bits * 1_000_000 / u64::from(DISPLAY_FREQUENCY_HZ));
    assert!(time < BETWEEN_REDRAWS, "one screen takes {time}");
}

/// Counts the clock pulses that the writes need.
struct BitCounter(Rc<RefCell<u64>>);

impl I2cErrorType for BitCounter {
    type Error = ErrorKind;
}

impl I2c for BitCounter {
    async fn transaction(
        &mut self,
        _: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        let [Operation::Write(bytes)] = operations else {
            panic!("the display is only written to");
        };
        // The address and each byte have 9 bits. The start and the stop take about one more each
        *self.0.borrow_mut() += (bytes.len() as u64 + 1) * 9 + 2;
        Ok(())
    }
}
