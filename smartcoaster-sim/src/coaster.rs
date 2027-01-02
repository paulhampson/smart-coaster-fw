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

//! Connects the tasks to each other and to the stand-ins, as `main.rs` in the application does.

use crate::hardware::{ClockChip, Flash, LED_COUNT, LedRing, LoadCell, Panel, Pin};
use crate::heap;
use crate::scheduler::{LastRuns, Scheduler};
use chrono::{NaiveDate, NaiveDateTime};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::{Duration, Instant, Timer};
use smart_leds::RGB8;
use smartcoaster_core::application::application_manager::ApplicationManager;
use smartcoaster_core::application::led_manager::LedManager;
use smartcoaster_core::application::messaging::ApplicationChannel;
use smartcoaster_core::application::weighing_manager::WeighingManager;
use smartcoaster_core::drink_monitor::drink_monitoring::DrinkMonitoring;
use smartcoaster_core::drink_monitor::messaging::DrinkMonitorChannel;
use smartcoaster_core::hmi::changed_rows::ChangedRows;
use smartcoaster_core::hmi::debounced_rotary_encoder::DebouncedRotaryEncoder;
use smartcoaster_core::hmi::debouncer::Debouncer;
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, Recorder};
use smartcoaster_core::hmi::inputs::hmi_input_handler;
use smartcoaster_core::hmi::messaging::{HmiChannel, UiActionChannel};
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::led::led_controller::LedController;
use smartcoaster_core::rtc::accessor::RtcAccessor;
use smartcoaster_core::rtc::control::RtcControl;
use smartcoaster_core::storage::error_log::ERROR_LOG;
use smartcoaster_core::storage::error_log::store::load_error_log;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::{finish_interrupted_clear, move_former_log};
use smartcoaster_core::storage::layout;
use smartcoaster_core::storage::settings::accessor::{FlashSettingsAccessor, initialise_settings};
use smartcoaster_core::storage::storage_manager::{
    StorageManagerSequentialStorage, StoredLogConfig,
};
use smartcoaster_core::storage::storage_task::process_waiting;
use smartcoaster_core::test_cli::{
    Channels, CommandInterface, Connection, Drive, Hardware, LastRequest, LedFrames, LedMirror,
    Line, LogCounter, LogFiller, Memory, Observer, ReadingLog, RecordedLeds, TestClock, TestGauge,
    WeightControl,
};
use smartcoaster_core::weight::messaging::{
    WeighingSystemOverChannel, WeightChannel, WeightRequestChannel,
};
use smartcoaster_core::weight::weight::WeightScale;
use std::cell::Cell;
use std::convert::Infallible;
use std::future::{Future, poll_fn};
use std::path::Path;
use std::pin::pin;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

type Storage = StorageManagerSequentialStorage<Flash>;

static STORAGE: Mutex<CriticalSectionRawMutex, Storage> = Mutex::new(Storage::new());
static DISPLAY_MIRROR: DisplayMirror = DisplayMirror::new();
static HMI_CHANNEL: HmiChannel = PubSubChannel::new();
static UI_ACTION_CHANNEL: UiActionChannel = PubSubChannel::new();
static WEIGHT_CHANNEL: WeightChannel = PubSubChannel::new();
static WEIGHT_REQUEST_CHANNEL: WeightRequestChannel = PubSubChannel::new();
static APP_CHANNEL: ApplicationChannel = PubSubChannel::new();
static DRINK_MONITOR_CHANNEL: DrinkMonitorChannel = PubSubChannel::new();

static WEIGHT_CONTROL: WeightControl = WeightControl::new();
static READINGS: ReadingLog = ReadingLog::new();
static FILLER: LogFiller = LogFiller::new();
static CLOCK_FAULT: AtomicBool = AtomicBool::new(false);
static LEDS: LedMirror<LED_COUNT> = LedMirror::new();
static LOG_COUNTER: LogCounter = LogCounter::new();
static OBSERVER: Observer = Observer::new();

/// Fixed, so that the About screen is always the same.
static BUILD_INFO: BuildInfo = BuildInfo {
    package_version: "2026.2.0",
    version: "1.2.3",
    bootloader_version: Some("0.5.0"),
    repository: "https://github.com/paulhampson/smart-coaster-fw",
    license: "GPL-3.0",
    git_tags: Some("v2026.2.0"),
    git_commit_hash_short: Some("abc1234"),
    git_dirty: Some(false),
};

fn log_config() -> StoredLogConfig {
    StoredLogConfig {
        storage_range: layout::CONSUMPTION_LOG,
        allow_overwrite_old: true,
    }
}

struct Simulated {
    clk: Pin,
    dt: Pin,
    button: Pin,
    last_runs: LastRuns,
    resetting: Rc<Cell<bool>>,
}

impl Simulated {
    fn pin(&self, line: Line) -> &Pin {
        match line {
            Line::EncoderClk => &self.clk,
            Line::EncoderDt => &self.dt,
            Line::Button => &self.button,
        }
    }
}

impl Hardware for Simulated {
    const BUILD: &str = "simulated";
    const PCB: &str = "none";

    fn drive(&mut self, line: Line, to: Drive) {
        self.pin(line).pull_low(to == Drive::Low);
    }

    fn is_low(&self, _line: Line) -> bool {
        false
    }

    fn leds(&self) -> [RGB8; LED_COUNT] {
        LEDS.colours()
    }

    fn led_frames(&self) -> LedFrames {
        LEDS.frames()
    }

    fn memory(&self) -> Memory {
        Memory {
            heap_used: heap::HEAP.used(),
            heap_peak: heap::peak(),
            heap_size: heap::size(),
            stack: None,
        }
    }

    fn tasks(&self, mut each: impl FnMut(&'static str, Instant)) {
        for (name, last_run) in self.last_runs.borrow().iter() {
            each(name, *last_run);
        }
    }

    fn reset(&mut self) {
        self.resetting.set(true);
    }

    async fn other(&mut self, command: &str) -> Option<Result<(), &'static str>> {
        let seconds = command.strip_prefix("sim advance ")?.trim();
        match seconds.parse::<f64>() {
            Ok(seconds) if (0.0..=1e6).contains(&seconds) => {
                Timer::after(Duration::from_millis((seconds * 1000.0) as u64)).await;
                Some(Ok(()))
            }
            _ => Some(Err("bad-argument")),
        }
    }
}

pub struct Coaster {
    scheduler: Scheduler,
    commands: CommandInterface<Simulated, Storage>,
    flash: Flash,
    clock: ClockChip,
    resetting: Rc<Cell<bool>>,
    starting_update_mode: Rc<Cell<bool>>,
}

const FLASH_FILE: &str = "flash";
const CLOCK_FILE: &str = "clock";
/// Takes the place of the state that the application stores for the bootloader
const UPDATE_MODE_FILE: &str = "update-mode";

impl Coaster {
    /// Turns the coaster on. Its flash and clock are as `save` left them, or new.
    pub fn start(folder: &Path) -> Self {
        heap::init();
        let new_clock = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
        let time = std::fs::read_to_string(folder.join(CLOCK_FILE)).ok();
        let time = time.map_or(new_clock.and_hms_opt(8, 0, 0).unwrap(), |time| {
            time.parse::<NaiveDateTime>().expect("a saved clock")
        });
        let contents = std::fs::read(folder.join(FLASH_FILE)).unwrap_or_default();
        let flash = Flash::new(contents, layout::PARTITION.len());
        let clock = ClockChip::new(time);

        let (clk, dt, button) = (Pin::default(), Pin::default(), Pin::default());
        let mut scheduler = Scheduler::new(heap::use_coasters);
        let starting_update_mode = Rc::new(Cell::new(false));
        spawn_tasks(
            &mut scheduler,
            &flash,
            &clock,
            [&clk, &dt, &button],
            starting_update_mode.clone(),
        );
        let resetting = Rc::new(Cell::new(false));
        let hardware = Simulated {
            clk,
            dt,
            button,
            last_runs: scheduler.last_runs.clone(),
            resetting: resetting.clone(),
        };
        let commands = CommandInterface {
            hardware,
            storage: &STORAGE,
            log: log_config(),
            display: &DISPLAY_MIRROR,
            weight: &WEIGHT_CONTROL,
            readings: &READINGS,
            filler: &FILLER,
            log_counter: &LOG_COUNTER,
            clock_fault: &CLOCK_FAULT,
            observer: &OBSERVER,
            channels: Channels {
                application: &APP_CHANNEL,
                drink_monitor: &DRINK_MONITOR_CHANNEL,
                input: &HMI_CHANNEL,
                ui_action: &UI_ACTION_CHANNEL,
                weight: &WEIGHT_CHANNEL,
                weight_request: &WEIGHT_REQUEST_CHANNEL,
            },
            build_info: &BUILD_INFO,
            clock: RtcAccessor::new().unwrap(),
            last: LastRequest::default(),
            encoder: None,
        };
        Self {
            scheduler,
            commands,
            flash,
            clock,
            resetting,
            starting_update_mode,
        }
    }

    pub fn handle(&mut self, request: &str, connection: &mut impl Connection) {
        let handled = self.commands.handle(request, connection);
        self.scheduler.run_until(handled);
    }

    pub fn resetting(&self) -> bool {
        self.resetting.get() || self.starting_update_mode.get()
    }

    pub fn save(&self, folder: &Path) {
        std::fs::write(folder.join(FLASH_FILE), self.flash.contents()).unwrap();
        let time = format!("{:?}", self.clock.now());
        std::fs::write(folder.join(CLOCK_FILE), time).unwrap();
        if self.starting_update_mode.get() {
            std::fs::write(folder.join(UPDATE_MODE_FILE), "").unwrap();
        }
    }
}

fn spawn_tasks(
    scheduler: &mut Scheduler,
    flash: &Flash,
    clock: &ClockChip,
    [clk, dt, button]: [&Pin; 3],
    starting_update_mode: Rc<Cell<bool>>,
) {
    // In the application, these run in the high-priority executor
    let settle = Duration::from_millis(4);
    let button = Debouncer::new(button.clone(), settle);
    let mut encoder = DebouncedRotaryEncoder::new(dt.clone(), clk.clone(), settle);
    let input = HMI_CHANNEL.publisher().unwrap();
    scheduler.spawn("input", async move {
        hmi_input_handler(input, button, &mut encoder).await;
    });

    let application = APP_CHANNEL.subscriber().unwrap();
    let drink_monitor = DRINK_MONITOR_CHANNEL.subscriber().unwrap();
    scheduler.spawn("led", async move {
        let settings = FlashSettingsAccessor;
        let leds = RecordedLeds {
            leds: LedRing,
            mirror: &LEDS,
        };
        let control = LedController::<LED_COUNT, _, _>::new(leds, settings).await;
        LedManager::new(control, application, drink_monitor)
            .run()
            .await;
    });

    let requests = WEIGHT_REQUEST_CHANNEL.subscriber().unwrap();
    let readings = WEIGHT_CHANNEL.publisher().unwrap();
    scheduler.spawn("weighing", async move {
        let gauge = TestGauge {
            gauge: LoadCell::new(),
            control: &WEIGHT_CONTROL,
            log: &READINGS,
        };
        let settings = FlashSettingsAccessor;
        let scale = WeightScale::new(gauge, settings).await.unwrap();
        WeighingManager::new(requests, readings, scale).run().await;
    });

    let clock = TestClock {
        clock: clock.clone(),
        fault: &CLOCK_FAULT,
    };
    scheduler.spawn("clock", async move {
        RtcControl::new(clock).run().await;
    });

    let commands = APP_CHANNEL.subscriber().unwrap();
    scheduler.spawn("observer", async move {
        OBSERVER.run(commands).await;
    });

    // And these in the low-priority executor
    let flash = flash.clone();
    scheduler.spawn("storage", async move {
        STORAGE
            .lock()
            .await
            .initialise(flash, layout::SETTINGS)
            .await;
        initialise_settings(&STORAGE).await;
        load_error_log(&STORAGE, &layout::ERROR_LOG, &ERROR_LOG).await;
        let former_log = StoredLogConfig {
            storage_range: layout::FORMER_CONSUMPTION_LOG,
            allow_overwrite_old: true,
        };
        let finished = finish_interrupted_clear(&STORAGE, &former_log, &log_config()).await;
        finished.expect("an interrupted clear can be finished");
        let moved = move_former_log(&STORAGE, &former_log, &log_config()).await;
        moved.expect("the former log can be moved");
        let process = async {
            loop {
                Timer::after(Duration::from_millis(200)).await;
                process_waiting(&STORAGE, &layout::ERROR_LOG, &ERROR_LOG, || {
                    starting_update_mode.set(true);
                    Ok::<_, Infallible>(())
                })
                .await;
            }
        };
        // On the coaster, this is another task of the same executor
        let log = log_config();
        let mut process = pin!(process);
        let mut fill = pin!(FILLER.run(&STORAGE, &log));
        let mut count = pin!(LOG_COUNTER.run(&STORAGE, &log));
        poll_fn(|context| {
            let _ = fill.as_mut().poll(context);
            let _ = count.as_mut().poll(context);
            process.as_mut().poll(context)
        })
        .await
    });

    let application = APP_CHANNEL.subscriber().unwrap();
    let requests = UI_ACTION_CHANNEL.publisher().unwrap();
    scheduler.spawn("display", async move {
        let settings = FlashSettingsAccessor;
        let display =
            Recorder::graphics_mode(ChangedRows::new(Panel, &DISPLAY_MIRROR), &DISPLAY_MIRROR);
        let mut manager =
            DisplayManager::new(display, application, requests, &settings, &BUILD_INFO).await;
        manager.run().await;
    });

    let scale = || {
        WeighingSystemOverChannel::new(
            WEIGHT_CHANNEL.subscriber().unwrap(),
            WEIGHT_REQUEST_CHANNEL.publisher().unwrap(),
        )
    };
    let mut manager =
        ApplicationManager::new(APP_CHANNEL.publisher().unwrap(), scale(), &heap::HEAP);
    let requests = UI_ACTION_CHANNEL.subscriber().unwrap();
    let input = HMI_CHANNEL.subscriber().unwrap();
    let drink_monitor = DRINK_MONITOR_CHANNEL.subscriber().unwrap();
    scheduler.spawn("application", async move {
        manager.run(requests, input, drink_monitor).await;
    });

    let log = HistoricalLogAccessor::new(log_config());
    let mut monitor =
        DrinkMonitoring::new(DRINK_MONITOR_CHANNEL.publisher().unwrap(), scale(), log);
    let application = APP_CHANNEL.subscriber().unwrap();
    scheduler.spawn("drink-monitor", async move {
        let settings = FlashSettingsAccessor;
        monitor.run(application, settings).await;
    });
}
