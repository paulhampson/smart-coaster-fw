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

//! The USB serial port that carries the commands.

use embassy_executor::Spawner;
use embassy_rp::peripherals::USB;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_rp::{Peri, bind_interrupts, pac};
use embassy_time::{Duration, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::{Builder, Config, UsbDevice};
use smartcoaster_core::test_cli::Connection;
use static_cell::StaticCell;

bind_interrupts!(struct UsbIrqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

type UsbDriver = Driver<'static, USB>;

pub const PACKET_SIZE: usize = 64;

// The same as in the bootloader. The product name tells them apart
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x4004;
const PRODUCT: &str = "SmartCoaster Test";

/// How long to wait for the computer to collect a packet. After that, nobody is reading.
const SEND_LIMIT: Duration = Duration::from_millis(500);

pub struct Port {
    serial: CdcAcmClass<'static, UsbDriver>,
    /// The computer stopped reading during this reply
    abandoned: bool,
}

impl Port {
    pub fn new(usb: Peri<'static, USB>, spawner: Spawner) -> Self {
        static CONFIG_DESCRIPTOR: StaticCell<[u8; 256]> = StaticCell::new();
        static BOS_DESCRIPTOR: StaticCell<[u8; 256]> = StaticCell::new();
        static CONTROL_BUFFER: StaticCell<[u8; 64]> = StaticCell::new();
        static STATE: StaticCell<State> = StaticCell::new();

        let mut config = Config::new(USB_VID, USB_PID);
        config.manufacturer = Some("SmartCoaster");
        config.product = Some(PRODUCT);
        config.serial_number = Some("12345678");
        config.max_power = 500;
        config.max_packet_size_0 = PACKET_SIZE as u8;
        let mut builder = Builder::new(
            Driver::new(usb, UsbIrqs),
            config,
            CONFIG_DESCRIPTOR.init([0; 256]),
            BOS_DESCRIPTOR.init([0; 256]),
            &mut [],
            CONTROL_BUFFER.init([0; 64]),
        );
        let state = STATE.init(State::new());
        let serial = CdcAcmClass::new(&mut builder, state, PACKET_SIZE as u16);
        spawner.must_spawn(usb_task(builder.build()));
        Self {
            serial,
            abandoned: false,
        }
    }

    pub async fn wait_connection(&mut self) {
        self.serial.wait_connection().await;
    }

    /// The number of bytes that came from the computer, or nothing if the connection has closed.
    pub async fn read(&mut self, packet: &mut [u8; PACKET_SIZE]) -> Option<usize> {
        self.abandoned = false;
        self.serial.read_packet(packet).await.ok()
    }

    async fn send_packet(&mut self, packet: &[u8]) {
        if !self.abandoned {
            let sent = with_timeout(SEND_LIMIT, self.serial.write_packet(packet)).await;
            self.abandoned = !matches!(sent, Ok(Ok(())));
        }
    }
}

impl Connection for Port {
    async fn send(&mut self, bytes: &[u8]) {
        for packet in bytes.chunks(PACKET_SIZE) {
            self.send_packet(packet).await;
        }
        // Without a short packet at the end, the computer waits for more
        if bytes.len().is_multiple_of(PACKET_SIZE) {
            self.send_packet(&[]).await;
        }
    }
}

/// Takes the coaster off the USB bus. A restart of the RP2040's processor does not.
pub fn detach() {
    pac::USB.sie_ctrl().modify(|w| w.set_pullup_en(false));
}

#[embassy_executor::task]
async fn usb_task(mut usb: UsbDevice<'static, UsbDriver>) {
    usb.run().await;
}
