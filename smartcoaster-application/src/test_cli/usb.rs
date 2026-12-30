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
use smartcoaster_core::test_cli::{Closed, PACKET_SIZE, PacketPort};
use static_cell::StaticCell;

bind_interrupts!(struct UsbIrqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

type UsbDriver = Driver<'static, USB>;

// The same as in the bootloader. The product name tells them apart
const USB_VID: u16 = 0x1209;
const USB_PID: u16 = 0x4004;
const PRODUCT: &str = "SmartCoaster Test";

pub struct Port {
    sender: Sender<'static, UsbDriver>,
    receiver: Receiver<'static, UsbDriver>,
    control: ControlChanged<'static>,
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
        let (sender, receiver, control) = serial.split_with_control();
        Self {
            sender,
            receiver,
            control,
        }
    }

    pub async fn wait_connection(&mut self) {
        self.receiver.wait_connection().await;
    }
}

impl PacketPort for Port {
    async fn write(&mut self, packet: &[u8]) -> Result<(), Closed> {
        self.sender.write_packet(packet).await.map_err(|_| Closed)
    }

    fn incoming(
        &mut self,
        packet: &mut [u8; PACKET_SIZE],
    ) -> (
        impl Future<Output = ()>,
        impl Future<Output = Result<usize, Closed>>,
    ) {
        let received = self.receiver.read_packet(packet);
        // The computer sets the control lines when a program opens or closes the port. The bus resets them
        (self.control.control_changed(), async {
            received.await.map_err(|_| Closed)
        })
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
