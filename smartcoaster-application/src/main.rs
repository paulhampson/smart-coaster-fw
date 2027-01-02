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

#![no_std]
#![no_main]

#[cfg(feature = "multicore")]
compile_error!("Check if https://github.com/embassy-rs/embassy/issues/1634 has been resolved");

// Re-add if multiple PCB revisions are supported
// #[cfg(all(feature = "pcb_rev1"))]
// compile_error!("cannot configure for XX and pcb_rev1 at the same time");

#[cfg(not(any(feature = "pcb_rev1")))]
compile_error!("no board configured - use feature \"pcb_rev1\"");

extern crate alloc;

#[cfg(not(feature = "test-cli"))]
mod hooks;
pub mod storage;
#[cfg(feature = "test-cli")]
mod test_cli;
mod ws2812_output;
#[cfg(feature = "test-cli")]
use test_cli::hooks;

use core::cell::RefCell;
use embassy_executor::{Executor, InterruptExecutor, SendSpawner, Spawner};
use embassy_time::{Delay, Duration, Timer};
#[allow(unused_imports)]
use {defmt_rtt as _, panic_probe as _};

use assign_resources::assign_resources;
use defmt::{Debug2Format, error, info};
use smartcoaster_core::hmi::changed_rows::ChangedRows;
use smartcoaster_core::hmi::debounced_rotary_encoder::DebouncedRotaryEncoder;
use smartcoaster_core::hmi::debouncer::Debouncer;
use smartcoaster_core::hmi::display::DisplayManager;
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, Recorder};
use smartcoaster_core::hmi::inputs::hmi_input_handler;
use smartcoaster_core::hmi::messaging::{
    HmiChannel, HmiChannelPublisher, HmiChannelSubscriber, UiActionChannel,
    UiActionChannelPublisher, UiActionChannelSubscriber,
};
use smartcoaster_core::weight::interface::hx711async::{Hx711Async, Hx711Gain};

use smartcoaster_messages::custom_data_types::VersionNumber;
use smartcoaster_messages::image_version;

use embassy_rp::Peri;
use embassy_rp::flash::FLASH_BASE;
use embassy_rp::gpio::{self, Input, Level, Output, OutputOpenDrain, Pull};
use embassy_rp::i2c::{self, Config};
#[cfg(feature = "multicore")]
use embassy_rp::multicore::{Stack, spawn_core1};
use embassy_rp::peripherals::{FLASH, I2C0, I2C1, PIO0};
use embassy_rp::pio::Pio;
use embassy_rp::pio_programs::ws2812::{PioWs2812, PioWs2812Program};
use embassy_rp::watchdog::Watchdog;
use embassy_rp::{bind_interrupts, flash, interrupt, peripherals, pio};
use embassy_sync::pubsub::PubSubChannel;
use sh1106::interface::I2cInterface;

use crate::ws2812_output::Ws2812Output;
use smartcoaster_core::application::application_manager::ApplicationManager;
use smartcoaster_core::application::led_manager::LedManager;
use smartcoaster_core::application::messaging::{
    ApplicationChannel, ApplicationChannelPublisher, ApplicationChannelSubscriber,
};
use smartcoaster_core::application::weighing_manager::WeighingManager;
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::weight::messaging::{
    WeighingSystemOverChannel, WeightChannel, WeightChannelPublisher, WeightRequestChannel,
    WeightRequestSubscriber,
};
use smartcoaster_core::weight::weight::WeightScale;
use smartcoaster_shared_utils::i2c_bus::{
    CLOCK_TRANSFER_LIMIT, DISPLAY_FREQUENCY_HZ, DISPLAY_WRITE_LIMIT, DataLine, TimeLimited,
    free_data_line,
};
use static_cell::StaticCell;

use crate::storage::log_config::Logs;
use crate::storage::storage_manager::{BlockingFlash, NV_STORAGE};
use core::ptr::{addr_of, addr_of_mut};
use cortex_m::peripheral::SCB;
use cortex_m_rt::entry;
use ds323x::Ds323x;
use embassy_boot_rp::{
    AlignedBuffer, BlockingFirmwareState, BlockingFirmwareUpdater, FirmwareUpdaterConfig,
};
use embassy_embedded_hal::flash::partition::BlockingPartition;
use embassy_rp::interrupt::{InterruptExt, Priority};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::{CriticalSectionRawMutex, NoopRawMutex};
use embedded_alloc::LlffHeap as Heap;
use smartcoaster_core::drink_monitor::drink_monitoring::DrinkMonitoring;
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitorChannel, DrinkMonitorChannelPublisher, DrinkMonitorChannelSubscriber,
};
use smartcoaster_core::led::led_controller::LedController;
use smartcoaster_core::rtc::control::RtcControl;
use smartcoaster_core::storage::error_log::ERROR_LOG;
use smartcoaster_core::storage::error_log::store::load_error_log;
use smartcoaster_core::storage::historical::accessor::HistoricalLogAccessor;
use smartcoaster_core::storage::historical::manager::{finish_interrupted_clear, move_former_log};
use smartcoaster_core::storage::layout;
use smartcoaster_core::storage::settings::accessor::{FlashSettingsAccessor, initialise_settings};
use smartcoaster_core::storage::storage_task::process_waiting;

// The test image puts its own allocator in front, to measure it
#[cfg_attr(not(feature = "test-cli"), global_allocator)]
static HEAP: Heap = Heap::empty();
/// A copy of the screen. Tests find it by name in the ELF file, and read it with a debug probe.
#[used]
#[unsafe(no_mangle)]
static DISPLAY_MIRROR: DisplayMirror = DisplayMirror::new();
static HMI_CHANNEL: HmiChannel = PubSubChannel::new();
static UI_ACTION_CHANNEL: UiActionChannel = PubSubChannel::new();
static WEIGHT_CHANNEL: WeightChannel = PubSubChannel::new();
static WEIGHT_REQUEST_CHANNEL: WeightRequestChannel = PubSubChannel::new();
static APP_CHANNEL: ApplicationChannel = PubSubChannel::new();
static DRINK_MONITOR_CHANNEL: DrinkMonitorChannel = PubSubChannel::new();

#[cfg(feature = "multicore")]
const CORE1_STACK_SIZE: usize = 16 * 1024;
const HEAP_SIZE: usize = 16 * 1024;
const DISPLAY_I2C_ADDRESS: u8 = 0x3C;

// Ensure this matches memory.x
const FLASH_SIZE: usize = 16 * 1024 * 1024; // TODO centralise this to make common across bootloader and application
const _NVM_PAGE_SIZE: usize = 256;

#[cfg(feature = "pcb_rev1")]
const LED_COUNT: usize = 12;

#[cfg(feature = "pcb_rev1")]
assign_resources! {
    display_i2c: DisplayI2cPins{
        sda_pin: PIN_20,
        scl_pin: PIN_21,
        i2c_peripheral: I2C0
    },
    hmi_inputs: HmiInputPins {
        rotary_dt_pin: PIN_24,
        rotary_clk_pin: PIN_23,
        push_btn_pin: PIN_25,
    },
    led_control: LedControlResources {
        pio: PIO0,
        dma_channel: DMA_CH0,
        data_pin: PIN_18,
        led_power_en: PIN_15,
    }
    strain_gauge_io: StrainGaugeResources {
        clk_pin: PIN_16,
        data_pin: PIN_17,
    }
    storage: StorageResources {
        flash: FLASH,
        dma_channel: DMA_CH1,
    }
    rtc: RtcResources {
        i2c_peripheral: I2C1,
        sda_pin: PIN_2,
        scl_pin: PIN_3,
    }
}

mod built_info {
    // The file has been placed there by the build script.
    include!(concat!(env!("OUT_DIR"), "/built.rs"));
}

/// The version of the package that this application is released in.
const PACKAGE_VERSION: &str = include_str!("../../PACKAGE_VERSION").trim_ascii();
const _: VersionNumber =
    VersionNumber::from_text(PACKAGE_VERSION).expect("the package version can be read");

/// All but the version of the bootloader, which is read when the application starts.
const BUILD_INFO: BuildInfo = BuildInfo {
    package_version: PACKAGE_VERSION,
    bootloader_version: None,
    version: built_info::PKG_VERSION,
    repository: built_info::PKG_REPOSITORY,
    license: built_info::PKG_LICENSE,
    git_tags: option_env!("BUILD_GIT_TAGS"),
    git_commit_hash_short: built_info::GIT_COMMIT_HASH_SHORT,
    git_dirty: built_info::GIT_DIRTY,
};

/// The version of the bootloader that is on the coaster. An update does not replace it, so it can be older than the
/// application. `None` if it does not give one, as in releases up to v2026.1.0.
fn bootloader_version() -> Option<&'static str> {
    // SAFETY: this is the start of flash, which can always be read. Only a debug probe writes to it.
    let flash = unsafe {
        core::slice::from_raw_parts(FLASH_BASE.cast(), image_version::BOOTLOADER_READ_SIZE)
    };
    let version = image_version::find_bootloader(flash)?;
    Some(alloc::format!("{version}").leak())
}

/// The version for the host tools to find in the image. `memory.x` puts it directly after the vector table.
#[used]
#[unsafe(link_section = ".image_version")]
static IMAGE_VERSION: [u8; image_version::BLOCK_SIZE] = image_version::block(
    VersionNumber::from_text(built_info::PKG_VERSION).expect("the version can be read"),
);

struct Core0HighPrioResources {
    hmi_inputs: HmiInputPins,
    led_control: LedControlResources,
    strain_gauge_io: StrainGaugeResources,
    rtc: RtcResources,
}

struct Core0LowPrioResources {
    storage: StorageResources,
}

struct Core1Resources {
    display_i2c: DisplayI2cPins,
}

bind_interrupts!(struct PioIrqs {
    PIO0_IRQ_0 => pio::InterruptHandler<PIO0>;
});

bind_interrupts!(struct I2cIrqs {
    I2C0_IRQ => i2c::InterruptHandler<I2C0>;
});

bind_interrupts!(struct I2c1Irqs {
    I2C1_IRQ => i2c::InterruptHandler<I2C1>;
});

static STARTED_BUILD_INFO: StaticCell<BuildInfo> = StaticCell::new();

static CORE0_LOW_PRIO_EXECUTOR: StaticCell<Executor> = StaticCell::new();
static CORE0_HIGH_PRIO_EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[cfg(feature = "multicore")]
static mut CORE1_STACK: Stack<CORE1_STACK_SIZE> = Stack::new();
#[cfg(feature = "multicore")]
static CORE1_LOW_PRIO_EXECUTOR: StaticCell<Executor> = StaticCell::new();

#[interrupt]
unsafe fn SWI_IRQ_0() {
    unsafe { CORE0_HIGH_PRIO_EXECUTOR.on_interrupt() }
}

#[entry]
fn main() -> ! {
    let p = embassy_rp::init(Default::default());
    let resources = split_resources! {p};

    // Initialize the allocator BEFORE it's used
    {
        use core::mem::MaybeUninit;

        /// Without the alignment, the allocator can leave out the first bytes.
        #[repr(align(8))]
        struct HeapMemory(#[allow(dead_code)] [MaybeUninit<u8>; HEAP_SIZE]);

        static mut HEAP_MEM: HeapMemory = HeapMemory([MaybeUninit::uninit(); HEAP_SIZE]);
        unsafe { HEAP.init(addr_of_mut!(HEAP_MEM) as usize, HEAP_SIZE) }
    }

    let build_info: &'static BuildInfo = STARTED_BUILD_INFO.init(BuildInfo {
        bootloader_version: bootloader_version(),
        ..BUILD_INFO
    });

    let core0_high_prio_resources = Core0HighPrioResources {
        hmi_inputs: resources.hmi_inputs,
        led_control: resources.led_control,
        strain_gauge_io: resources.strain_gauge_io,
        rtc: resources.rtc,
    };
    let core0_low_prio_resources = Core0LowPrioResources {
        storage: resources.storage,
    };
    let core1_resources = Core1Resources {
        display_i2c: resources.display_i2c,
    };

    // Override bootloader watchdog
    let _watchdog = Watchdog::new(p.WATCHDOG);

    #[cfg(feature = "multicore")]
    {
        info!("Launching application across cores");
        spawn_core1(
            p.CORE1,
            unsafe { &mut *addr_of_mut!(CORE1_STACK) },
            move || {
                let executor1 = CORE1_LOW_PRIO_EXECUTOR.init(Executor::new());
                executor1.run(|spawner| core1_main(spawner, core1_resources, &HEAP, build_info));
            },
        );
    }

    interrupt::SWI_IRQ_0.set_priority(Priority::P2);
    let core0_hp_spawner = CORE0_HIGH_PRIO_EXECUTOR.start(interrupt::SWI_IRQ_0);
    core0_high_prio_main(core0_hp_spawner, core0_high_prio_resources);
    #[cfg(feature = "test-cli")]
    test_cli::spawn(core0_hp_spawner, p.USB, build_info);

    let core0_lp_executor = CORE0_LOW_PRIO_EXECUTOR.init(Executor::new());
    core0_lp_executor.run(|spawner| {
        core0_low_prio_main(spawner, core0_low_prio_resources);
        #[cfg(not(feature = "multicore"))]
        core1_main(spawner, core1_resources, &HEAP, build_info)
    });
}

fn core0_low_prio_main(spawner: Spawner, resources: Core0LowPrioResources) {
    info!("Spawning storage task");
    spawner.must_spawn(storage_task(resources.storage));
}

fn core0_high_prio_main(spawner: SendSpawner, resources: Core0HighPrioResources) {
    info!("Spawning HMI task");
    spawner.must_spawn(hmi_input_task(
        resources.hmi_inputs,
        HMI_CHANNEL.publisher().unwrap(),
    ));
    info!("Spawning LED task");
    spawner.must_spawn(led_task(
        resources.led_control,
        APP_CHANNEL.subscriber().unwrap(),
        DRINK_MONITOR_CHANNEL.subscriber().unwrap(),
    ));
    info!("Spawning Weighing task");
    spawner.must_spawn(weighing_task(
        resources.strain_gauge_io,
        WEIGHT_REQUEST_CHANNEL.subscriber().unwrap(),
        WEIGHT_CHANNEL.publisher().unwrap(),
    ));
    info!("Spawning RTC task");
    spawner.must_spawn(rtc_task(resources.rtc));
}

fn core1_main(
    spawner: Spawner,
    resources: Core1Resources,
    heap: &'static Heap,
    build_info: &'static BuildInfo,
) {
    spawner.must_spawn(display_task(
        resources.display_i2c,
        APP_CHANNEL.subscriber().unwrap(),
        UI_ACTION_CHANNEL.publisher().unwrap(),
        build_info,
    ));
    #[cfg(feature = "test-cli")]
    test_cli::spawn_low_priority(spawner);

    let ws = WeighingSystemOverChannel::new(
        WEIGHT_CHANNEL.subscriber().unwrap(),
        WEIGHT_REQUEST_CHANNEL.publisher().unwrap(),
    );
    spawner.must_spawn(application_task(
        APP_CHANNEL.publisher().unwrap(),
        HMI_CHANNEL.subscriber().unwrap(),
        UI_ACTION_CHANNEL.subscriber().unwrap(),
        DRINK_MONITOR_CHANNEL.subscriber().unwrap(),
        ws,
        heap,
    ));

    let drink_monitor_ws = WeighingSystemOverChannel::new(
        WEIGHT_CHANNEL.subscriber().unwrap(),
        WEIGHT_REQUEST_CHANNEL.publisher().unwrap(),
    );
    spawner.must_spawn(drink_monitor_task(
        DRINK_MONITOR_CHANNEL.publisher().unwrap(),
        APP_CHANNEL.subscriber().unwrap(),
        drink_monitor_ws,
    ));
}

#[embassy_executor::task]
async fn rtc_task(mut rtc_resources: RtcResources) {
    match free_data_line(
        &mut open_drain(rtc_resources.sda_pin.reborrow()),
        &mut open_drain(rtc_resources.scl_pin.reborrow()),
        &mut Delay,
    ) {
        DataLine::Free => {}
        DataLine::Freed => info!("The clock chip held its data line, and has let go"),
        DataLine::Held => error!("The clock chip's I2C lines are held low"),
    }
    let i2c = i2c::I2c::new_async(
        rtc_resources.i2c_peripheral,
        rtc_resources.scl_pin,
        rtc_resources.sda_pin,
        I2c1Irqs,
        Config::default(),
    );

    let mut rtc = Ds323x::new_ds3231(TimeLimited {
        bus: i2c,
        limit: CLOCK_TRANSFER_LIMIT,
    });
    rtc.use_int_sqw_output_as_interrupt()
        .unwrap_or_else(|e| error!("unable to set RTC interrupt signal: {}", Debug2Format(&e)));
    let mut rtc_control = RtcControl::new(hooks::clock(rtc));
    hooks::task::clock(rtc_control.run()).await;
}

static FLASH_MUTEX: StaticCell<Mutex<CriticalSectionRawMutex, RefCell<BlockingFlash>>> =
    StaticCell::new();

/// The place where the bootloader looks for what it must do at the next start.
fn boot_state_partition(
    flash: &'static Mutex<CriticalSectionRawMutex, RefCell<BlockingFlash>>,
) -> BlockingPartition<'static, CriticalSectionRawMutex, BlockingFlash> {
    unsafe extern "C" {
        static __bootloader_state_start: u32;
        static __bootloader_state_end: u32;
    }
    // `memory.x` gives these as addresses that count from the start of flash
    let start = addr_of!(__bootloader_state_start) as u32;
    let end = addr_of!(__bootloader_state_end) as u32;
    BlockingPartition::new(flash, start, end - start)
}

#[embassy_executor::task]
async fn storage_task(storage_resources: StorageResources) {
    let flash = embassy_rp::flash::Flash::<FLASH, flash::Blocking, FLASH_SIZE>::new_blocking(
        storage_resources.flash,
    );

    // Initialise with NoopRawMutex for firmware updater only
    let flash_mutex_updater = Mutex::<NoopRawMutex, _>::new(RefCell::new(flash));
    let config =
        FirmwareUpdaterConfig::from_linkerfile_blocking(&flash_mutex_updater, &flash_mutex_updater);

    info!("Marking boot ok");
    let mut aligned = AlignedBuffer([0; 1]);
    let mut updater = BlockingFirmwareUpdater::new(config, &mut aligned.0);
    updater
        .mark_booted()
        .expect("Unable to mark boot successful");

    // Now re-wrap the refcell with CriticalSectionRawMutex
    let refcell_flash = flash_mutex_updater.into_inner();
    let flash_mutex = Mutex::<CriticalSectionRawMutex, _>::new(refcell_flash);
    let flash_mutex: &'static _ = FLASH_MUTEX.init(flash_mutex);
    let mut aligned = AlignedBuffer([0; 1]);
    let mut boot_state =
        BlockingFirmwareState::new(boot_state_partition(flash_mutex), &mut aligned.0);

    storage::storage_manager::initialise_storage(flash_mutex, layout::PARTITION, layout::SETTINGS)
        .await;

    initialise_settings(&NV_STORAGE).await;
    load_error_log(&NV_STORAGE, &layout::ERROR_LOG, &ERROR_LOG).await;
    let former_log = Logs::FormerConsumptionLog.get_config();
    let log = Logs::ConsumptionLog.get_config();
    if let Err(e) = finish_interrupted_clear(&NV_STORAGE, &former_log, &log).await {
        error!("Unable to finish clearing the log: {}", e);
    }
    if let Err(e) = move_former_log(&NV_STORAGE, &former_log, &log).await {
        // It is still there, and the next start tries again
        error!("Unable to move the former log: {}", e);
    }

    loop {
        hooks::task::storage(Timer::after(Duration::from_millis(200))).await;
        // This task has the priority of the display task, whose writes block. A reset from here is never in the middle of one
        let start_update_mode = || match boot_state.mark_dfu() {
            Ok(()) => {
                hooks::before_reset();
                SCB::sys_reset()
            }
            Err(e) => Err(e),
        };
        let waiting = process_waiting(
            &NV_STORAGE,
            &layout::ERROR_LOG,
            &ERROR_LOG,
            start_update_mode,
        );
        hooks::task::storage(waiting).await;
    }
}

#[embassy_executor::task]
async fn hmi_input_task(
    hmi_input_pins: HmiInputPins,
    hmi_event_channel: HmiChannelPublisher<'static>,
) {
    let rotary_dt = hmi_input_pins.rotary_dt_pin;
    let rotary_clk = hmi_input_pins.rotary_clk_pin;
    let debounced_btn = Debouncer::new(
        Input::new(hmi_input_pins.push_btn_pin, Pull::Up),
        Duration::from_millis(4),
    );

    let mut rotary_encoder = DebouncedRotaryEncoder::new(
        Input::new(rotary_dt, Pull::Up),
        Input::new(rotary_clk, Pull::Up),
        Duration::from_millis(4),
    );

    let input = hmi_input_handler(hmi_event_channel, debounced_btn, &mut rotary_encoder);
    hooks::task::input(input).await;
}

/// An I2C line that is let go. The I2C driver sets the pin up again when it takes it.
fn open_drain<'d>(pin: Peri<'d, impl gpio::Pin>) -> OutputOpenDrain<'d> {
    let mut line = OutputOpenDrain::new(pin, Level::High);
    line.set_pullup(true);
    line
}

#[embassy_executor::task]
async fn display_task(
    mut display_i2c_pins: DisplayI2cPins,
    app_subscriber: ApplicationChannelSubscriber<'static>,
    ui_action_publisher: UiActionChannelPublisher<'static>,
    build_info: &'static BuildInfo,
) {
    match free_data_line(
        &mut open_drain(display_i2c_pins.sda_pin.reborrow()),
        &mut open_drain(display_i2c_pins.scl_pin.reborrow()),
        &mut Delay,
    ) {
        DataLine::Free => {}
        DataLine::Freed => info!("The display held its data line, and has let go"),
        DataLine::Held => error!("The display's I2C lines are held low"),
    }
    let mut i2c_config = Config::default();
    i2c_config.frequency = DISPLAY_FREQUENCY_HZ;
    let i2c = i2c::I2c::new_async(
        display_i2c_pins.i2c_peripheral,
        display_i2c_pins.scl_pin,
        display_i2c_pins.sda_pin,
        I2cIrqs,
        i2c_config,
    );

    let settings = FlashSettingsAccessor;
    let limited = TimeLimited {
        bus: i2c,
        limit: DISPLAY_WRITE_LIMIT,
    };
    let display_interface = I2cInterface::new(limited, DISPLAY_I2C_ADDRESS);
    let changed_rows = ChangedRows::new(display_interface, &DISPLAY_MIRROR);
    let display = Recorder::graphics_mode(changed_rows, &DISPLAY_MIRROR);
    let mut display_manager = DisplayManager::new(
        display,
        app_subscriber,
        ui_action_publisher,
        &settings,
        build_info,
    )
    .await;
    hooks::task::display(display_manager.run()).await;
}

#[embassy_executor::task]
async fn led_task(
    led_pio_resources: LedControlResources,
    application_subscriber: ApplicationChannelSubscriber<'static>,
    drink_monitor_subscriber: DrinkMonitorChannelSubscriber<'static>,
) {
    let _led_power_en_output = Output::new(led_pio_resources.led_power_en, Level::High);

    let Pio {
        mut common, sm0, ..
    } = Pio::new(led_pio_resources.pio, PioIrqs);
    let program = PioWs2812Program::new(&mut common);
    let pio_ws2812: PioWs2812<'_, PIO0, 0, LED_COUNT> = PioWs2812::new(
        &mut common,
        sm0,
        led_pio_resources.dma_channel,
        led_pio_resources.data_pin,
        &program,
    );
    let settings = FlashSettingsAccessor;
    let led_control = LedController::new(hooks::leds(Ws2812Output(pio_ws2812)), settings).await;

    let mut led_manager = LedManager::new(
        led_control,
        application_subscriber,
        drink_monitor_subscriber,
    );
    hooks::task::led(led_manager.run()).await;
}

#[embassy_executor::task]
async fn weighing_task(
    strain_gauge_resources: StrainGaugeResources,
    weight_request_subscriber: WeightRequestSubscriber<'static>,
    weight_event_sender: WeightChannelPublisher<'static>,
) {
    let clk_pin_out = hooks::gauge_clock(Output::new(strain_gauge_resources.clk_pin, Level::Low));
    let data_pin = Input::new(strain_gauge_resources.data_pin, Pull::Up);
    let strain_gauge = Hx711Async::new(clk_pin_out, data_pin, Hx711Gain::Gain128);
    let settings = FlashSettingsAccessor;
    let weight_scale = WeightScale::new(hooks::gauge(strain_gauge), settings)
        .await
        .unwrap();

    let mut weighing_manager =
        WeighingManager::new(weight_request_subscriber, weight_event_sender, weight_scale);
    hooks::task::weighing(weighing_manager.run()).await;
}

#[embassy_executor::task]
async fn application_task(
    app_channel_sender: ApplicationChannelPublisher<'static>,
    hmi_channel_receiver: HmiChannelSubscriber<'static>,
    ui_action_channel_receiver: UiActionChannelSubscriber<'static>,
    drink_monitor_receiver: DrinkMonitorChannelSubscriber<'static>,
    weight_interface: WeighingSystemOverChannel,
    heap: &'static Heap,
) {
    let mut application_manager =
        ApplicationManager::new(app_channel_sender, weight_interface, heap);
    let run = application_manager.run(
        ui_action_channel_receiver,
        hmi_channel_receiver,
        drink_monitor_receiver,
    );
    hooks::task::application(run).await;
}

#[embassy_executor::task]
async fn drink_monitor_task(
    drink_monitor_publisher: DrinkMonitorChannelPublisher<'static>,
    application_channel_subscriber: ApplicationChannelSubscriber<'static>,
    weight_interface: WeighingSystemOverChannel,
) {
    let settings = FlashSettingsAccessor;
    let monitoring_log = HistoricalLogAccessor::new(Logs::ConsumptionLog.get_config());
    let mut drink_monitor =
        DrinkMonitoring::new(drink_monitor_publisher, weight_interface, monitoring_log);
    let run = drink_monitor.run(application_channel_subscriber, settings);
    hooks::task::drink_monitor(run).await;
}
