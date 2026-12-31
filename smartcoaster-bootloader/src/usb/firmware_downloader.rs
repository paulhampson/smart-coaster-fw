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

use core::cell::RefCell;
use defmt::info;
use embassy_boot_rp::{AlignedBuffer, BootLoaderConfig, FirmwareUpdaterConfig};
use embassy_executor::Spawner;
use embassy_rp::peripherals::USB;
use embassy_rp::{Peri, bind_interrupts};

use crate::status_messaging::BootloaderStatusChannelPublisher;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};
use smartcoaster_bootloader_core::firmware_download::{
    VersionNumber, firmware_download, image_version,
};
use static_cell::StaticCell;

bind_interrupts!(struct UsbIrqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

const MAX_PACKET_SIZE: u8 = 64;

// Accepted USB PID from pid.codes
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x4004;

/// Worked out when the bootloader is built, so a version that cannot be read stops the build.
const BOOTLOADER_VERSION: VersionNumber =
    VersionNumber::from_text(env!("CARGO_PKG_VERSION")).expect("the version can be read");

/// The version for the application to find in flash. `memory.x` puts it directly after the vector table.
#[used]
#[unsafe(link_section = ".image_version")]
static IMAGE_VERSION: [u8; image_version::BLOCK_SIZE] = image_version::block(BOOTLOADER_VERSION);

pub struct FirmwareDownloader {
    status_publisher: BootloaderStatusChannelPublisher<'static>,
}

impl FirmwareDownloader {
    pub fn new(status_publisher: BootloaderStatusChannelPublisher<'static>) -> Self {
        Self { status_publisher }
    }

    pub async fn start<F: NorFlash>(
        &self,
        usb_peripheral: Peri<'static, USB>,
        flash: &Mutex<NoopRawMutex, RefCell<F>>,
        spawner: Spawner,
    ) {
        // Create the driver, from the HAL.
        let driver = Driver::new(usb_peripheral, UsbIrqs);

        let config = FirmwareUpdaterConfig::from_linkerfile_blocking(&flash, &flash);
        let mut aligned = AlignedBuffer([0; 1]);
        // The incoming partition is one sector larger than the application's, which is what limits an image
        let active = BootLoaderConfig::from_linkerfile_blocking(&flash, &flash, &flash).active;
        let max_image_size = active.capacity();

        let usb_config = {
            let mut config = embassy_usb::Config::new(USB_VID, USB_PID);
            config.manufacturer = Some("SmartCoaster");
            config.product = Some("SmartCoaster Bootloader");
            config.serial_number = Some("12345678"); // TODO get this from flash device
            config.max_power = 500;
            config.max_packet_size_0 = MAX_PACKET_SIZE;
            config
        };

        // Create embassy-usb DeviceBuilder using the driver and config.
        // It needs some buffers for building the descriptors.
        let mut builder = {
            static CONFIG_DESCRIPTOR: StaticCell<[u8; 256]> = StaticCell::new();
            static BOS_DESCRIPTOR: StaticCell<[u8; 256]> = StaticCell::new();
            static CONTROL_BUF: StaticCell<[u8; 64]> = StaticCell::new();

            let builder = embassy_usb::Builder::new(
                driver,
                usb_config,
                CONFIG_DESCRIPTOR.init([0; 256]),
                BOS_DESCRIPTOR.init([0; 256]),
                &mut [], // no msos descriptors
                CONTROL_BUF.init([0; 64]),
            );
            builder
        };

        static STATE: StaticCell<State> = StaticCell::new();
        let state = STATE.init(State::new());
        let mut class = { CdcAcmClass::new(&mut builder, state, 64) };

        let usb = builder.build();

        spawner.spawn(usb_task(usb)).unwrap();

        class.wait_connection().await;
        let (mut sender, receiver) = class.split();

        static RX_BUF: StaticCell<[u8; 1024]> = StaticCell::new();
        let rx_buf = RX_BUF.init([0u8; 1024]); // TODO need to get max message size
        let mut buffered_rx = receiver.into_buffered(rx_buf);

        // Do stuff with the class! We don't handle disconnection as it powers off the device anyway.
        let serial_usb_fut = async {
            info!("Connected");
            firmware_download(
                &mut sender,
                &mut buffered_rx,
                config,
                &mut aligned.0,
                max_image_size,
                BOOTLOADER_VERSION,
                |status| self.status_publisher.publish_immediate(status),
            )
            .await;
        };

        serial_usb_fut.await;
    }
}

#[embassy_executor::task]
async fn usb_task(mut usb: embassy_usb::UsbDevice<'static, Driver<'static, USB>>) {
    usb.run().await;
}
