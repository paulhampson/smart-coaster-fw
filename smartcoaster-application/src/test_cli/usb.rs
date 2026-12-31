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
use embassy_usb::class::cdc_acm::{CdcAcmClass, ControlChanged, Receiver, Sender, State};
use embassy_usb::{Builder, Config, UsbDevice};
use smartcoaster_core::test_cli::{
    Closed, PACKET_SIZE, PacketConnection, PacketReader, PacketWriter, PortControl,
};
use static_cell::StaticCell;

bind_interrupts!(struct UsbIrqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

type UsbDriver = Driver<'static, USB>;

// The same as in the bootloader. The product name tells them apart
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x4004;
const PRODUCT: &str = "SmartCoaster Test";

pub struct Output(Sender<'static, UsbDriver>);

pub struct Input {
    receiver: Receiver<'static, UsbDriver>,
    /// The number of the receiver's endpoint
    endpoint: usize,
}

pub struct Control(ControlChanged<'static>);

pub fn connect(
    usb: Peri<'static, USB>,
    spawner: Spawner,
) -> PacketConnection<Output, Input, Control> {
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
    let endpoint = last_out_endpoint();
    spawner.must_spawn(usb_task(builder.build()));
    let (sender, receiver, control) = serial.split_with_control();
    PacketConnection::new(
        Output(sender),
        Input { receiver, endpoint },
        Control(control),
    )
}

/// The driver does not tell which endpoint it gave to the serial port. It has just given out the last one, and sets the
/// buffer address of each.
fn last_out_endpoint() -> usize {
    (1..16)
        .rev()
        .find(|n| {
            let control = pac::USB_DPRAM.ep_out_control(n - 1).read();
            control.buffer_address() != 0
        })
        .unwrap()
}

impl Input {
    pub async fn wait_connection(&mut self) {
        self.receiver.wait_connection().await;
    }
}

impl PacketWriter for Output {
    async fn write(&mut self, packet: &[u8]) -> Result<(), Closed> {
        self.0.write_packet(packet).await.map_err(|_| Closed)
    }
}

impl PacketReader for Input {
    async fn read(&mut self, packet: &mut [u8; PACKET_SIZE]) -> Result<usize, Closed> {
        self.receiver.read_packet(packet).await.map_err(|_| Closed)
    }

    fn is_waiting(&mut self) -> bool {
        // As the driver does. It can only read the packet, and that makes room for the next one
        let buffer = pac::USB_DPRAM.ep_out_buffer_control(self.endpoint).read();
        !buffer.available(0)
    }
}

impl PortControl for Control {
    async fn reopened(&self) {
        // The computer sets the control lines when a program opens or closes the port. The bus resets them
        self.0.control_changed().await;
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
