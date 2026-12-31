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

//! Requests and replies over a port that carries packets, such as USB serial. What one program leaves behind must not
//! affect the next one.

use super::{Connection, LastRequest, RequestReader};
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, with_timeout};

pub const PACKET_SIZE: usize = 64;

/// How long to wait for the computer to collect a packet. After that, nobody is reading.
const SEND_LIMIT: Duration = Duration::from_millis(500);

/// The connection has closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed;

pub trait PacketPort {
    /// Ends when there is room for the packet. If it is dropped before, the packet is not sent.
    async fn write(&mut self, packet: &[u8]) -> Result<(), Closed>;

    /// Two things to wait for: that a program opens or closes the port, and the next packet, of which it gives the length.
    /// Dropping them loses nothing. The first is ready before any packet that a program sends after it opened the port.
    fn incoming(
        &mut self,
        packet: &mut [u8; PACKET_SIZE],
    ) -> (
        impl Future<Output = ()>,
        impl Future<Output = Result<usize, Closed>>,
    );
}

pub struct PacketConnection<P> {
    port: P,
    /// The computer stopped reading during this reply
    abandoned: bool,
    /// The last packet that was sent ends in the middle of a line
    line_open: bool,
}

impl<P: PacketPort> PacketConnection<P> {
    pub const fn new(port: P) -> Self {
        Self {
            port,
            abandoned: false,
            line_open: false,
        }
    }

    pub fn port(&mut self) -> &mut P {
        &mut self.port
    }

    /// Waits for the next packet, and gives its length. If a program opens or closes the port, removes an unfinished
    /// request and forgets the last one, so that the next program can use the same request.
    pub async fn receive(
        &mut self,
        packet: &mut [u8; PACKET_SIZE],
        requests: &mut RequestReader,
        last: &mut LastRequest,
    ) -> Result<usize, Closed> {
        self.abandoned = false;
        loop {
            let (reopened, received) = self.port.incoming(packet);
            // Looks at the first one first
            match select(reopened, received).await {
                Either::First(()) => {
                    requests.clear();
                    *last = LastRequest::default();
                }
                Either::Second(received) => return received,
            }
        }
    }

    async fn send_packet(&mut self, packet: &[u8]) {
        if self.abandoned {
            return;
        }
        let sent = with_timeout(SEND_LIMIT, self.port.write(packet)).await;
        self.abandoned = sent != Ok(Ok(()));
        if !self.abandoned
            && let Some(last) = packet.last()
        {
            self.line_open = *last != b'\n';
        }
    }
}

impl<P: PacketPort> Connection for PacketConnection<P> {
    async fn send(&mut self, bytes: &[u8]) {
        if self.line_open {
            // The reply before this one was cut off. Its last line must not take the first of this one with it
            self.send_packet(b"\n").await;
        }
        for packet in bytes.chunks(PACKET_SIZE) {
            self.send_packet(packet).await;
        }
        // Without a short packet at the end, the computer waits for more
        if bytes.len().is_multiple_of(PACKET_SIZE) {
            self.send_packet(&[]).await;
        }
    }
}
