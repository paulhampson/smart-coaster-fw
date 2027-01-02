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

//! Carries out the commands.

use super::fill::LogFiller;
use super::inject::WeightControl;
use super::log_counter::{LogCounter, count};
use super::observe::LedFrames;
use super::protocol::{Connection, MAX_REPLY, MAX_REQUEST, parse_request, reply_line};
use super::readings::{KEPT_READINGS, ReadingLog};
use super::status::Observer;
use crate::application::application_state::ApplicationState;
use crate::application::messaging::ApplicationChannel;
use crate::drink_monitor::log_data::DrinkMonitorLogData;
use crate::drink_monitor::messaging::{DrinkMonitorChannel, MonitoringStateSubstates};
use crate::hmi::display_recorder::DisplayMirror;
use crate::hmi::messaging::{HmiChannel, UiActionChannel};
use crate::hmi::screens::monitoring::MAX_SCREENS;
use crate::hmi::screens::settings_menu::monitoring_options::MonitoringTargetPeriodOptions;
use crate::hmi::screens::settings_screens::about::BuildInfo;
use crate::rtc::accessor::{RtcAccessor, set_date_time};
use crate::storage::error_log::{ERROR_LOG, ErrorEnd};
use crate::storage::historical::{LogEncodeDecode, RetrievedLogEntry};
use crate::storage::settings::accessor::{FlashSettingsAccessor, is_save_waiting};
use crate::storage::settings::messaging::SETTINGS_CHANNEL;
use crate::storage::settings::{SettingValue, SettingsAccessor, SettingsAccessorId};
use crate::storage::storage_manager::{LogRecord, StorageManager, StoredLogConfig};
use crate::weight::messaging::{WeightChannel, WeightRequestChannel};
use chrono::{NaiveDateTime, TimeDelta};
use core::fmt::{Arguments, Write};
use core::ops::ControlFlow;
use core::sync::atomic::{AtomicBool, Ordering};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_time::{Duration, Instant, Timer, with_timeout};
use heapless::String;
use micromath::F32Ext;
use smart_leds::RGB8;

const CLICK: Duration = Duration::from_millis(50);
/// Between the two edges of an encoder step
const ENCODER_LEAD: Duration = Duration::from_millis(6);
/// Steps a second, as when a person turns the encoder without hurrying
const ENCODER_SPEED: u64 = 10;
/// Fast enough to be quicker than a person. Each edge still outlasts the debouncer.
const MAX_ENCODER_SPEED: u64 = 50;
const POLL: Duration = Duration::from_millis(5);
/// How long the coaster may take to do what a command asks
const TIME_LIMIT: Duration = Duration::from_secs(3);
/// How long `status` waits for the storage. It must answer within a second.
const STORAGE_LIMIT: Duration = Duration::from_millis(500);

/// Largest reading of the 24-bit converter
const MAX_COUNTS: f32 = 8_388_607.0;

/// The converter has no more bits than this to discard
const MAX_NOISE_BITS: u8 = 24;

/// In bytes of the log. A record takes more than this
const SMALLEST_RECORD: usize = 32;

const BAD_ARGUMENT: &str = "bad-argument";
const TOO_LONG: &str = "too-long";
const UNKNOWN_COMMAND: &str = "unknown-command";
const NOT_CALIBRATED: &str = "not-calibrated";
const STORAGE: &str = "storage";
const TIMED_OUT: &str = "timed-out";

const SETTINGS: [(&str, SettingsAccessorId); 12] = [
    ("led-brightness", SettingsAccessorId::SystemLedBrightness),
    (
        "display-brightness",
        SettingsAccessorId::SystemDisplayBrightness,
    ),
    ("display-timeout", SettingsAccessorId::DisplayTimeoutMinutes),
    ("layout", SettingsAccessorId::MonitoringDisplayIndex),
    ("empty-limit", SettingsAccessorId::EmptyCoasterLimitGrams),
    ("target-type", SettingsAccessorId::MonitoringTargetType),
    ("target-daily", SettingsAccessorId::MonitoringTargetDaily),
    ("target-hourly", SettingsAccessorId::MonitoringTargetHourly),
    ("target-time", SettingsAccessorId::MonitoringDailyTargetTime),
    ("tare", SettingsAccessorId::WeighingSystemTareOffset),
    (
        "gradient",
        SettingsAccessorId::WeighingSystemCalibrationGradient,
    ),
    (
        "noise-bits",
        SettingsAccessorId::WeighingSystemBitsToDiscard,
    ),
];

/// The three lines of the encoder and its button. They are high unless something connects them to ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    EncoderClk,
    EncoderDt,
    Button,
}

pub struct Memory {
    pub heap_used: usize,
    pub heap_peak: usize,
    pub heap_size: usize,
    /// `None` if it cannot be measured
    pub stack: Option<StackUse>,
}

pub struct StackUse {
    pub peak: usize,
    pub size: usize,
}

/// What a command does to an input line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    Low,
    High,
    /// The button or encoder has the line again
    LetGo,
}

/// What differs between the simulated coaster and a real one.
pub trait Hardware {
    /// `simulated`, or `test` for the test image
    const BUILD: &str;
    const PCB: &str;

    fn drive(&mut self, line: Line, to: Drive);
    /// Whether the button or encoder itself holds the line low, whatever a command does to it.
    fn is_low(&self, line: Line) -> bool;
    fn leds(&self) -> [RGB8; 12];
    fn led_frames(&self) -> LedFrames;
    fn memory(&self) -> Memory;
    /// Calls `each` with the name of each task and when it last ran.
    fn tasks(&self, each: impl FnMut(&'static str, Instant));
    /// Restarts the coaster. It may return if the restart comes later.
    fn reset(&mut self);

    /// Commands that only this coaster has. Gives nothing if it does not know the command.
    async fn other(&mut self, _command: &str) -> Option<Result<(), &'static str>> {
        None
    }
}

/// The channels between the tasks.
#[derive(Clone, Copy)]
pub struct Channels {
    pub application: &'static ApplicationChannel,
    pub drink_monitor: &'static DrinkMonitorChannel,
    pub input: &'static HmiChannel,
    pub ui_action: &'static UiActionChannel,
    pub weight: &'static WeightChannel,
    pub weight_request: &'static WeightRequestChannel,
}

pub struct CommandInterface<H, S: 'static> {
    pub hardware: H,
    pub storage: &'static Mutex<CriticalSectionRawMutex, S>,
    pub log: StoredLogConfig,
    pub display: &'static DisplayMirror,
    pub weight: &'static WeightControl,
    pub readings: &'static ReadingLog,
    pub filler: &'static LogFiller,
    pub log_counter: &'static LogCounter,
    pub clock_fault: &'static AtomicBool,
    pub observer: &'static Observer,
    pub channels: Channels,
    pub build_info: &'static BuildInfo,
    pub clock: RtcAccessor,
    pub last: LastRequest,
    /// Whether the encoder's lines are low, in the order clock and data, while a command has them
    pub encoder: Option<[bool; 2]>,
}

/// The last request that changed something, and the final line of its reply.
#[derive(Default)]
pub struct LastRequest {
    request: String<MAX_REQUEST>,
    reply: String<MAX_REPLY>,
}

/// Sends the data lines of one reply.
struct Replies<'a, C> {
    sequence: u32,
    connection: &'a mut C,
}

impl<C: Connection> Replies<'_, C> {
    async fn data(&mut self, text: Arguments<'_>) {
        let line = reply_line(self.sequence, format_args!(": {text}"));
        self.connection.send(line.as_bytes()).await;
    }
}

type Outcome = Result<(), &'static str>;

impl<H, S> CommandInterface<H, S>
where
    H: Hardware,
    S: StorageManager + Send,
{
    /// Carries out one request, and sends the whole reply.
    pub async fn handle(&mut self, request: &str, connection: &mut impl Connection) {
        let request = request.trim();
        let Some((sequence, command)) = parse_request(request) else {
            // Damaged or not a request. The host sends it again
            return;
        };
        if request.len() > MAX_REQUEST {
            let reply = reply_line(sequence, format_args!("err {TOO_LONG}"));
            connection.send(reply.as_bytes()).await;
            return;
        }
        if self.last.request == request {
            connection.send(self.last.reply.as_bytes()).await;
            return;
        }

        let mut replies = Replies {
            sequence,
            connection,
        };
        let mut words = [""; 4];
        let mut count = 0;
        for word in command.split_ascii_whitespace() {
            if let Some(slot) = words.get_mut(count) {
                *slot = word;
            }
            count += 1;
        }
        let words = words.get(..count).unwrap_or(&[]);

        // A command that only reads can safely be carried out again, so its reply is not kept. It also shows that the
        // reply to the request before it has arrived
        let read = self.read(words, &mut replies).await;
        let reads_only = read.is_some();
        let outcome = match read {
            Some(outcome) => outcome,
            None => self.act(command, words).await,
        };
        let reply = match outcome {
            Ok(()) => reply_line(sequence, format_args!("ok")),
            Err(reason) => reply_line(sequence, format_args!("err {reason}")),
        };
        if reads_only {
            self.last = LastRequest::default();
        } else {
            self.last.request = String::try_from(request).unwrap_or_default();
            self.last.reply = reply.clone();
        }
        connection.send(reply.as_bytes()).await;
        if outcome.is_ok() && words == ["reset"] {
            self.hardware.reset();
        }
    }

    /// Commands that change nothing.
    async fn read(
        &mut self,
        words: &[&str],
        replies: &mut Replies<'_, impl Connection>,
    ) -> Option<Outcome> {
        let outcome = match *words {
            ["version"] => self.version(replies).await,
            ["status"] => self.status(replies).await,
            ["rtc", "get"] => {
                let now = self.clock.get_date_time();
                replies.data(format_args!("{now:?}")).await;
                Ok(())
            }
            ["setting", "get", name] => self.get_setting(name, replies).await,
            ["log", how @ ("count" | "read")] => {
                let count = match how {
                    "read" => self.log_counter.read().await.ok_or(STORAGE),
                    _ => self.log_count().await,
                };
                match count {
                    Ok(count) => {
                        replies.data(format_args!("{count}")).await;
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            ["log", "dump", count] => match count.parse() {
                Ok(count) => self.dump_log(count, replies).await,
                Err(_) => Err(BAD_ARGUMENT),
            },
            ["weight", "readings", after] => match after.parse() {
                Ok(after) => {
                    self.list_readings(after, replies).await;
                    Ok(())
                }
                Err(_) => Err(BAD_ARGUMENT),
            },
            ["errors"] => {
                self.list_errors(replies).await;
                Ok(())
            }
            ["display", "info"] => {
                let number = self.display.read().map(|frame| frame.number);
                let (on, contrast) = (self.display.is_on(), self.display.contrast());
                match number {
                    Some(frame) => {
                        let line = format_args!("frame={frame} on={on} contrast={contrast}");
                        replies.data(line).await;
                        Ok(())
                    }
                    None => Err(TIMED_OUT),
                }
            }
            ["display", "dump"] => self.dump_display(replies).await,
            ["led", "get"] => {
                let mut colours = String::<96>::new();
                for led in self.hardware.leds() {
                    let _ = write!(colours, " {:02X}{:02X}{:02X}", led.r, led.g, led.b);
                }
                replies.data(format_args!("{}", colours.trim_start())).await;
                Ok(())
            }
            ["led", "frames"] => {
                let LedFrames { number, last, late } = self.hardware.led_frames();
                let ms = last.as_millis();
                let line = format_args!("number={number} ms={ms} late={late}");
                replies.data(line).await;
                Ok(())
            }
            ["tasks"] => self.tasks(replies).await,
            ["mem"] => {
                let memory = self.hardware.memory();
                let (used, peak, size) = (memory.heap_used, memory.heap_peak, memory.heap_size);
                let line = format_args!("heap-used={used} heap-peak={peak} heap-size={size}");
                replies.data(line).await;
                if let Some(StackUse { peak, size }) = memory.stack {
                    let line = format_args!("stack-peak={peak} stack-size={size}");
                    replies.data(line).await;
                }
                Ok(())
            }
            _ => return None,
        };
        Some(outcome)
    }

    /// Commands that change something.
    async fn act(&mut self, command: &str, words: &[&str]) -> Outcome {
        match *words {
            ["btn", "press"] => {
                self.hardware.drive(Line::Button, Drive::Low);
                Ok(())
            }
            ["btn", "release"] => {
                self.hardware.drive(Line::Button, Drive::LetGo);
                Ok(())
            }
            ["btn", "click"] => self.hold_button(CLICK).await,
            ["btn", "hold", time] => {
                let time = time.parse().map_err(|_| BAD_ARGUMENT)?;
                self.hold_button(Duration::from_millis(time)).await
            }
            ["enc", steps] => self.turn(steps, None).await,
            ["enc", steps, speed] => self.turn(steps, Some(speed)).await,
            ["weight", "real"] => {
                self.weight.set_counts(None);
                Ok(())
            }
            ["weight", "raw", counts] => self.set_counts(counts.parse().ok()),
            ["weight", "set", grams] => self.set_weight(grams).await,
            ["weight", "noise", counts] => {
                let noise = counts.parse().ok().filter(|n| *n <= MAX_COUNTS as u32);
                self.weight.set_noise(noise.ok_or(BAD_ARGUMENT)?);
                Ok(())
            }
            ["fault", part, state @ ("on" | "off")] => {
                match part {
                    "scale" => self.weight.set_fault(state == "on"),
                    "rtc" => self.clock_fault.store(state == "on", Ordering::Relaxed),
                    _ => return Err(BAD_ARGUMENT),
                }
                Ok(())
            }
            ["rtc", "set", time] => {
                let time = time.parse::<NaiveDateTime>();
                self.set_clock(time.map_err(|_| BAD_ARGUMENT)?).await
            }
            ["setting", "set", name, value] => self.set_setting(name, value).await,
            ["log", "clear"] => {
                let cleared = self.filler.clear().await;
                cleared.map_err(|_| STORAGE)
            }
            ["log", "fill", count] => {
                let now = self.clock.get_date_time();
                self.fill_log(count, now).await
            }
            ["log", "fill", count, last] => {
                let last = last.parse().map_err(|_| BAD_ARGUMENT)?;
                self.fill_log(count, last).await
            }
            ["reset"] => Ok(()),
            // Shows that the computer notices a panic
            ["panic"] => panic!("asked for by a test command"),
            _ => {
                let other = self.hardware.other(command).await;
                other.unwrap_or(Err(UNKNOWN_COMMAND))
            }
        }
    }

    async fn version(&self, replies: &mut Replies<'_, impl Connection>) -> Outcome {
        let version = self.build_info.version;
        let package = self.build_info.package_version;
        let bootloader = self.build_info.bootloader_version.unwrap_or("unknown");
        let commit = self.build_info.git_commit_hash_short.unwrap_or("-");
        let (build, pcb) = (H::BUILD, H::PCB);
        let line = format_args!(
            "version={version} package={package} bootloader={bootloader} commit={commit} build={build} pcb={pcb}"
        );
        replies.data(line).await;
        Ok(())
    }

    async fn status(&self, replies: &mut Replies<'_, impl Connection>) -> Outcome {
        let status = self.observer.status();
        let mode = match status.mode {
            MonitoringTargetPeriodOptions::Daily => "daily",
            MonitoringTargetPeriodOptions::Hourly => "hourly",
        };
        let (state, message) = name_and_message(&status.state);
        let (substate, reason) = match status.substate {
            MonitoringStateSubstates::Error(reason) => ("Error", Some(reason)),
            MonitoringStateSubstates::WaitingForActivity => ("WaitingForActivity", None),
            MonitoringStateSubstates::VesselRemoved => ("VesselRemoved", None),
            MonitoringStateSubstates::VesselPlaced => ("VesselPlaced", None),
        };
        let stored = self.setting(SettingsAccessorId::MonitoringDisplayIndex);
        let mut layout = String::<5>::new();
        let _ = match with_timeout(STORAGE_LIMIT, stored).await {
            Ok(stored) => write!(layout, "{}", layout_number(stored)),
            Err(_) => layout.write_str("-"),
        };
        let line = format_args!("state={state} substate={substate} layout={layout}");
        replies.data(line).await;
        let (total, last_hour, day) = (status.total, status.last_hour, status.day_rate);
        let line = format_args!("total={total:.1} last-hour={last_hour:.1} day-rate={day:.1}");
        replies.data(line).await;
        let (rate, target) = (status.target_rate, status.target);
        let line = format_args!("mode={mode} target={target:.1} target-rate={rate:.1}");
        replies.data(line).await;
        if let Some(weight) = status.weight {
            replies.data(format_args!("weight={weight:.1}")).await;
        }
        if let Some(message) = message.or(reason) {
            replies.data(format_args!("message={message}")).await;
        }
        Ok(())
    }

    async fn tasks(&self, replies: &mut Replies<'_, impl Connection>) -> Outcome {
        let mut tasks = heapless::Vec::<(&'static str, u64), 12>::new();
        self.hardware.tasks(|name, last_run| {
            let _ = tasks.push((name, last_run.elapsed().as_millis()));
        });
        for (name, idle) in tasks {
            replies
                .data(format_args!("task={name} idle-ms={idle}"))
                .await;
        }
        let channels = [
            ("application", self.channels.application.len()),
            ("drink-monitor", self.channels.drink_monitor.len()),
            ("input", self.channels.input.len()),
            ("ui-action", self.channels.ui_action.len()),
            ("weight", self.channels.weight.len()),
            ("weight-request", self.channels.weight_request.len()),
            ("settings", SETTINGS_CHANNEL.len()),
        ];
        for (name, waiting) in channels {
            replies
                .data(format_args!("channel={name} waiting={waiting}"))
                .await;
        }
        Ok(())
    }

    async fn hold_button(&mut self, time: Duration) -> Outcome {
        self.hardware.drive(Line::Button, Drive::Low);
        Timer::after(time).await;
        self.hardware.drive(Line::Button, Drive::LetGo);
        Timer::after(CLICK).await;
        Ok(())
    }

    /// Both lines change at each step. The one that changes first gives the direction.
    async fn turn(&mut self, steps: &str, speed: Option<&str>) -> Outcome {
        let steps: i32 = steps.parse().map_err(|_| BAD_ARGUMENT)?;
        let speed = speed.map_or(Ok(ENCODER_SPEED), str::parse);
        let speed = speed
            .ok()
            .filter(|speed| (1..=MAX_ENCODER_SPEED).contains(speed));
        let step = Duration::from_millis(1000 / speed.ok_or(BAD_ARGUMENT)?);
        const LINES: [Line; 2] = [Line::EncoderClk, Line::EncoderDt];
        let resting = LINES.map(|line| self.hardware.is_low(line));
        let mut low = self.encoder.unwrap_or(resting);
        for (line, low) in LINES.into_iter().zip(low) {
            self.hardware.drive(line, level(low));
        }
        let (first, second) = if steps > 0 { (0, 1) } else { (1, 0) };
        for _ in 0..steps.unsigned_abs() {
            for (index, wait) in [(first, ENCODER_LEAD), (second, step - ENCODER_LEAD)] {
                low[index] = !low[index];
                self.hardware.drive(LINES[index], level(low[index]));
                Timer::after(wait).await;
            }
        }
        // Letting go while the levels differ would be one more step
        let resting = LINES.map(|line| self.hardware.is_low(line));
        self.encoder = (low != resting).then_some(low);
        if self.encoder.is_none() {
            for line in LINES {
                self.hardware.drive(line, Drive::LetGo);
            }
        }
        Ok(())
    }

    fn set_counts(&self, counts: Option<i32>) -> Outcome {
        let in_range = counts.filter(|counts| counts.unsigned_abs() <= MAX_COUNTS as u32);
        self.weight.set_counts(Some(in_range.ok_or(BAD_ARGUMENT)?));
        Ok(())
    }

    /// The reverse of what the scale does with a reading.
    async fn set_weight(&self, grams: &str) -> Outcome {
        let grams: f32 = grams.parse().map_err(|_| BAD_ARGUMENT)?;
        let calibration = (
            self.setting(SettingsAccessorId::WeighingSystemTareOffset)
                .await,
            self.setting(SettingsAccessorId::WeighingSystemCalibrationGradient)
                .await,
            self.setting(SettingsAccessorId::WeighingSystemBitsToDiscard)
                .await,
        );
        let (
            Some(SettingValue::Float(tare)),
            Some(SettingValue::Float(gradient)),
            Some(SettingValue::SmallUInt(noise_bits)),
        ) = calibration
        else {
            return Err(NOT_CALIBRATED);
        };
        let reading = grams / gradient + tare;
        // Rounding would turn a value that is not a number into 0
        if !reading.is_finite() {
            return Err(BAD_ARGUMENT);
        }
        let counts = F32Ext::round(reading) * (1u32 << noise_bits.min(MAX_NOISE_BITS)) as f32;
        if counts.abs() > MAX_COUNTS {
            return Err(BAD_ARGUMENT);
        }
        self.set_counts(Some(counts as i32))
    }

    async fn set_clock(&mut self, time: NaiveDateTime) -> Outcome {
        set_date_time(time);
        let set = async {
            // The clock can move on by a second before it is read
            while !(TimeDelta::zero()..TimeDelta::seconds(2))
                .contains(&(self.clock.wait_for_next_second().await - time))
            {}
        };
        with_timeout(TIME_LIMIT, set).await.map_err(|_| TIMED_OUT)
    }

    async fn setting(&self, id: SettingsAccessorId) -> Option<SettingValue> {
        FlashSettingsAccessor.get_setting(id).await
    }

    async fn get_setting(&self, name: &str, replies: &mut Replies<'_, impl Connection>) -> Outcome {
        match self.setting(setting_id(name)?).await {
            None | Some(SettingValue::Default) => replies.data(format_args!("unset")).await,
            Some(SettingValue::Float(value)) => replies.data(format_args!("{value}")).await,
            Some(SettingValue::SmallUInt(value)) => replies.data(format_args!("{value}")).await,
            Some(SettingValue::UInt(value)) => replies.data(format_args!("{value}")).await,
            Some(SettingValue::Time(value)) => replies.data(format_args!("{value:?}")).await,
            Some(SettingValue::DateTime(value)) => {
                replies.data(format_args!("{value:?}")).await;
            }
        }
        Ok(())
    }

    async fn set_setting(&self, name: &str, value: &str) -> Outcome {
        let id = setting_id(name)?;
        let value = setting_value(id, value).ok_or(BAD_ARGUMENT)?;
        let settings = FlashSettingsAccessor;
        let saved = settings.save_setting(id, value).await;
        saved.map_err(|_| STORAGE)?;
        let stored = async {
            // If it cannot be written, the old value comes back
            while is_save_waiting().await || self.setting(id).await != Some(value) {
                Timer::after(POLL).await;
            }
        };
        with_timeout(TIME_LIMIT, stored)
            .await
            .map_err(|_| TIMED_OUT)
    }

    async fn log_count(&self) -> Result<usize, &'static str> {
        count(self.storage, &self.log).await.ok_or(STORAGE)
    }

    /// The newest records, with the oldest of them first. If any cannot be decoded, the others are sent, then an error.
    async fn dump_log(&self, wanted: usize, replies: &mut Replies<'_, impl Connection>) -> Outcome {
        // Counting holds up the other tasks, for seconds if the log is full
        let can_be_all = wanted >= self.log.storage_range.len() / SMALLEST_RECORD;
        let mut to_skip = if can_be_all {
            0
        } else {
            self.log_count().await?.saturating_sub(wanted)
        };
        let mut outcome = Ok(());
        let send = async |record: &LogRecord| {
            if to_skip > 0 {
                to_skip -= 1;
                return ControlFlow::Continue(());
            }
            let entry = RetrievedLogEntry::from_buffer(record.buffer());
            let data = entry
                .as_ref()
                .map(|entry| DrinkMonitorLogData::from_bytes(&entry.data));
            let (Ok(entry), Ok(Ok(data))) = (&entry, data) else {
                outcome = Err(STORAGE);
                return ControlFlow::Continue(());
            };
            let (time, drink) = (entry.timestamp, data.get_last_consumption());
            let total = data.total();
            let line = format_args!("time={time:?} drink={drink:.1} total={total:.1}");
            replies.data(line).await;
            ControlFlow::Continue(())
        };
        let mut storage = self.storage.lock().await;
        let read = storage.read_log(&self.log, send).await;
        read.map_err(|_| STORAGE)?;
        outcome
    }

    /// Each is found by its number, because the scale goes on while a line is sent.
    async fn list_readings(&self, mut after: u32, replies: &mut Replies<'_, impl Connection>) {
        // New ones during the reply are for the next command
        for _ in 0..KEPT_READINGS {
            let Some(reading) = self.readings.next_after(after) else {
                return;
            };
            after = reading.number;
            let (ms, high) = (reading.ms, reading.high_us);
            let mut counts = String::<11>::new();
            let _ = match reading.counts {
                Some(value) => write!(counts, "{value}"),
                None => counts.write_str("error"),
            };
            let line = format_args!("number={after} ms={ms} counts={counts} high-us={high}");
            replies.data(line).await;
        }
    }

    /// The newest first. Each is found again by its number, because the log cannot stay locked while a line is sent.
    async fn list_errors(&self, replies: &mut Replies<'_, impl Connection>) {
        let mut before = u32::MAX;
        let next = |before| {
            ERROR_LOG.with(|log| {
                let number = log.numbers_newest_first().find(|number| *number < before)?;
                log.get(number)
            })
        };
        while let Some(error) = next(before) {
            before = error.number;
            let (count, name) = (error.count, error.name());
            let mut times = String::<48>::new();
            let _ = match error.first {
                Some(first) => write!(times, "from={first:?}"),
                None => write!(times, "from=unknown"),
            };
            let _ = match error.end {
                ErrorEnd::Now => write!(times, " to=now"),
                ErrorEnd::At(end) => write!(times, " to={end:?}"),
                ErrorEnd::NotKnown => write!(times, " to=unknown"),
            };
            let line = format_args!("number={before} {times} count={count} error={name}");
            replies.data(line).await;
        }
    }

    /// Adds records of no consumption, one minute apart.
    async fn fill_log(&self, count: &str, last: NaiveDateTime) -> Outcome {
        let count = count.parse().map_err(|_| BAD_ARGUMENT)?;
        let filled = self.filler.fill(count, last).await;
        filled.map_err(|_| STORAGE)
    }

    async fn dump_display(&self, replies: &mut Replies<'_, impl Connection>) -> Outcome {
        const BYTES_PER_LINE: usize = 64;
        let complete = async {
            loop {
                match self.display.read() {
                    Some(frame) => return frame,
                    None => Timer::after(POLL).await,
                }
            }
        };
        let frame = with_timeout(TIME_LIMIT, complete)
            .await
            .map_err(|_| TIMED_OUT)?;
        for (number, bytes) in frame.bytes().chunks(BYTES_PER_LINE).enumerate() {
            let mut line = String::<{ 2 * BYTES_PER_LINE }>::new();
            for byte in bytes {
                let _ = write!(line, "{byte:02X}");
            }
            replies.data(format_args!("{number:02} {line}")).await;
        }
        Ok(())
    }
}

/// The number of a monitoring screen, from 1, as `status` gives it.
fn level(low: bool) -> Drive {
    if low { Drive::Low } else { Drive::High }
}

pub fn layout_number(stored: Option<SettingValue>) -> u16 {
    match stored {
        Some(SettingValue::SmallUInt(layout)) => u16::from(layout) + 1,
        _ => 1,
    }
}

/// The name of a state without what is in it, and the message of an error screen.
fn name_and_message(state: &ApplicationState) -> (String<32>, Option<&'static str>) {
    let mut name = String::<64>::new();
    let _ = write!(name, "{state:?}");
    let short = name.split('(').next().unwrap_or_default();
    let message = match state {
        ApplicationState::ErrorScreenWithMessage(message) => Some(*message),
        _ => None,
    };
    (String::try_from(short).unwrap_or_default(), message)
}

fn setting_id(name: &str) -> Result<SettingsAccessorId, &'static str> {
    let setting = SETTINGS.iter().find(|(known, _)| *known == name);
    setting.map(|(_, id)| *id).ok_or(BAD_ARGUMENT)
}

/// Reads a value of the type that the firmware stores for the setting. Gives nothing for one that the firmware cannot use.
fn setting_value(id: SettingsAccessorId, text: &str) -> Option<SettingValue> {
    use SettingsAccessorId as Id;
    match id {
        Id::WeighingSystemTareOffset | Id::WeighingSystemCalibrationGradient => {
            let value = text.parse().ok().filter(|value: &f32| value.is_finite());
            value.map(SettingValue::Float)
        }
        Id::MonitoringTargetDaily | Id::MonitoringTargetHourly => {
            text.parse().ok().map(SettingValue::UInt)
        }
        Id::EmptyCoasterLimitGrams => {
            let limits = id.get_numeric_properties()?;
            let range = limits.minimum_value..=limits.maximum_value;
            let value = text.parse().ok().filter(|value| range.contains(value));
            value.map(SettingValue::UInt)
        }
        Id::MonitoringDailyTargetTime => text.parse().ok().map(SettingValue::Time),
        Id::SystemLedBrightness
        | Id::SystemDisplayBrightness
        | Id::WeighingSystemBitsToDiscard
        | Id::MonitoringTargetType
        | Id::DisplayTimeoutMinutes
        | Id::MonitoringDisplayIndex => {
            let largest = match id {
                Id::WeighingSystemBitsToDiscard => MAX_NOISE_BITS,
                Id::MonitoringTargetType => MonitoringTargetPeriodOptions::Hourly.into(),
                Id::MonitoringDisplayIndex => MAX_SCREENS - 1,
                _ => u8::MAX,
            };
            let value = text.parse().ok().filter(|value| *value <= largest);
            value.map(SettingValue::SmallUInt)
        }
    }
}
