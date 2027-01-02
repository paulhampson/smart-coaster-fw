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

//! The test command interface, in the test image only (verification plan, section 4).

pub mod hooks;
mod usb;

use crate::storage::log_config::Logs;
use crate::storage::storage_manager::{BlockingAsyncPartition, NV_STORAGE};
use crate::{
    APP_CHANNEL, DISPLAY_MIRROR, DRINK_MONITOR_CHANNEL, HEAP, HMI_CHANNEL, LED_COUNT,
    UI_ACTION_CHANNEL, WEIGHT_CHANNEL, WEIGHT_REQUEST_CHANNEL,
};
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::addr_of;
use core::sync::atomic::{AtomicBool, Ordering};
use cortex_m::peripheral::SCB;
use cortex_m_rt::STACK_PAINT_VALUE;
use embassy_executor::{SendSpawner, Spawner};
use embassy_rp::Peri;
use embassy_rp::pac::IO_BANK0;
use embassy_rp::pac::io::vals::{Inover, Irqover, Oeover, Outover};
use embassy_rp::peripherals::USB;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Instant, Timer};
use portable_atomic::AtomicUsize;
use smart_leds::RGB8;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::rtc::accessor::RtcAccessor;
use smartcoaster_core::storage::storage_manager::StorageManagerSequentialStorage;
use smartcoaster_core::test_cli::{
    Channels, CommandInterface, Drive, Hardware, LastRequest, LedFrames, LedMirror, Line,
    LogCounter, LogFiller, Memory, Observer, ReadingLog, StackUse, WeightControl,
};

static WEIGHT_CONTROL: WeightControl = WeightControl::new();
static READINGS: ReadingLog = ReadingLog::new();
static FILLER: LogFiller = LogFiller::new();
static CLOCK_FAULT: AtomicBool = AtomicBool::new(false);
static LEDS: LedMirror<LED_COUNT> = LedMirror::new();
static LOG_COUNTER: LogCounter = LogCounter::new();
static OBSERVER: Observer = Observer::new();
static RESET: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// The heap, and the most that was ever in use.
struct MeasuredHeap {
    peak: AtomicUsize,
}

#[global_allocator]
static MEASURED_HEAP: MeasuredHeap = MeasuredHeap {
    peak: AtomicUsize::new(0),
};

// SAFETY: every call goes on to the heap that the application uses in a release
unsafe impl GlobalAlloc for MeasuredHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let address = unsafe { HEAP.alloc(layout) };
        self.peak.fetch_max(HEAP.used(), Ordering::Relaxed);
        address
    }

    unsafe fn dealloc(&self, address: *mut u8, layout: Layout) {
        unsafe { HEAP.dealloc(address, layout) }
    }
}

struct Coaster;

impl Hardware for Coaster {
    const BUILD: &str = "test";
    const PCB: &str = "1";

    fn drive(&mut self, line: Line, to: Drive) {
        IO_BANK0.gpio(pin(line)).ctrl().modify(|w| match line {
            // Its line rests high, so the RP2040 can pull it low
            Line::Button => {
                let low = to == Drive::Low;
                w.set_outover(if low { Outover::LOW } else { Outover::NORMAL });
                w.set_oeover(if low { Oeover::ENABLE } else { Oeover::NORMAL });
            }
            // Its contacts can rest closed. Only what the chip reads can be changed in both directions
            Line::EncoderClk | Line::EncoderDt => {
                let (input, interrupt) = match to {
                    Drive::Low => (Inover::LOW, Irqover::LOW),
                    Drive::High => (Inover::HIGH, Irqover::HIGH),
                    Drive::LetGo => (Inover::NORMAL, Irqover::NORMAL),
                };
                w.set_inover(input);
                w.set_irqover(interrupt);
            }
        });
    }

    fn is_low(&self, line: Line) -> bool {
        !IO_BANK0.gpio(pin(line)).status().read().infrompad()
    }

    fn leds(&self) -> [RGB8; LED_COUNT] {
        LEDS.colours()
    }

    fn led_frames(&self) -> LedFrames {
        LEDS.frames()
    }

    fn memory(&self) -> Memory {
        Memory {
            heap_used: HEAP.used(),
            heap_peak: MEASURED_HEAP.peak.load(Ordering::Relaxed),
            // A little less than `HEAP_SIZE` if the linker puts the heap at an address that is not a multiple of 4
            heap_size: HEAP.used() + HEAP.free(),
            stack: Some(stack_use()),
        }
    }

    fn tasks(&self, mut each: impl FnMut(&'static str, Instant)) {
        for task in hooks::task::ALL {
            each(task.name, task.last_run());
        }
    }

    fn reset(&mut self) {
        RESET.signal(());
    }
}

fn pin(line: Line) -> usize {
    match line {
        Line::EncoderClk => 23,
        Line::EncoderDt => 24,
        Line::Button => 25,
    }
}

/// Finds how much of the paint, put there at start-up, has been written over.
fn stack_use() -> StackUse {
    unsafe extern "C" {
        static __sheap: u32;
        static _stack_start: u32;
    }
    let (end, start) = (addr_of!(__sheap), addr_of!(_stack_start));
    let size = start as usize - end as usize;
    let words = size / size_of::<u32>();
    // SAFETY: this is all RAM, and aligned. A word that changes while it is read does no harm
    let unused =
        (0..words).take_while(|i| unsafe { end.add(*i).read_volatile() } == STACK_PAINT_VALUE);
    StackUse {
        peak: size - unused.count() * size_of::<u32>(),
        size,
    }
}

pub fn spawn(spawner: SendSpawner, usb: Peri<'static, USB>, build_info: &'static BuildInfo) {
    spawner.must_spawn(observer_task());
    spawner.must_spawn(command_task(usb, build_info));
}

/// Call this with the executor of the display and storage tasks. A write to the display blocks that executor, so a reset
/// from one of its tasks never comes in the middle of a transfer.
pub fn spawn_low_priority(spawner: Spawner) {
    spawner.must_spawn(reset_task());
    spawner.must_spawn(fill_task());
    spawner.must_spawn(log_counter_task());
}

#[embassy_executor::task]
async fn fill_task() {
    let log = Logs::ConsumptionLog.get_config();
    FILLER.run(&NV_STORAGE, &log).await;
}

#[embassy_executor::task]
async fn log_counter_task() {
    let log = Logs::ConsumptionLog.get_config();
    LOG_COUNTER.run(&NV_STORAGE, &log).await;
}

#[embassy_executor::task]
async fn reset_task() {
    RESET.wait().await;
    // Time for the computer to collect the reply, and then to see that the port has gone
    Timer::after_millis(50).await;
    usb::detach();
    Timer::after_millis(50).await;
    SCB::sys_reset();
}

#[embassy_executor::task]
async fn observer_task() {
    OBSERVER.run(APP_CHANNEL.subscriber().unwrap()).await;
}

#[embassy_executor::task]
async fn command_task(usb: Peri<'static, USB>, build_info: &'static BuildInfo) {
    // The USB parts cannot be sent to another executor, so they are made in the one that uses them
    // SAFETY: this is an embassy executor
    let spawner = unsafe { Spawner::for_current_executor().await };
    let mut connection = usb::connect(usb, spawner);
    let mut commands =
        CommandInterface::<_, StorageManagerSequentialStorage<BlockingAsyncPartition>> {
            hardware: Coaster,
            storage: &NV_STORAGE,
            log: Logs::ConsumptionLog.get_config(),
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
            build_info,
            clock: RtcAccessor::new().unwrap(),
            last: LastRequest::default(),
            encoder: None,
        };
    loop {
        connection.reader().wait_connection().await;
        connection.serve(&mut commands).await;
    }
}
