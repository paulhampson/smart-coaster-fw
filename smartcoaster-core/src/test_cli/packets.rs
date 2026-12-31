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

use super::{CommandInterface, Connection, Hardware, LastRequest, RequestReader};
use crate::storage::storage_manager::StorageManager;
use core::cell::Cell;
use core::future::poll_fn;
use core::task::Poll;
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant, Timer, with_timeout};

pub const PACKET_SIZE: usize = 64;

/// How long to wait for the computer to collect a packet. After that, nobody is reading.
const SEND_LIMIT: Duration = Duration::from_millis(500);

/// How long the computer may take to throw away what a program had not sent when it closed the port. Until then, the
/// packet that waits here must stay, because it keeps the next one out.
const CLOSE_LIMIT: Duration = Duration::from_millis(20);

/// The connection has closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed;

pub trait PacketWriter {
    /// Ends when there is room for the packet. If it is dropped before, the packet is not sent.
    async fn write(&mut self, packet: &[u8]) -> Result<(), Closed>;
}

/// Has room for one packet. The computer keeps the next one until that is read.
pub trait PacketReader {
    /// Gives the length of the next packet. Dropping it loses nothing.
    async fn read(&mut self, packet: &mut [u8; PACKET_SIZE]) -> Result<usize, Closed>;

    /// Whether a packet has arrived that is not read yet.
    fn is_waiting(&mut self) -> bool;
}

pub trait PortControl {
    /// Waits until a program opens or closes the port. It is ready before any packet that a program sends after it opened
    /// the port. Dropping it loses nothing.
    async fn reopened(&self);
}

pub struct PacketConnection<W, R, C> {
    output: Output<W>,
    reader: R,
    control: C,
    /// When to throw away the packet that waits. It arrived before a program opened or closed the port
    discard_at: Option<Instant>,
}

impl<W: PacketWriter, R: PacketReader, C: PortControl> PacketConnection<W, R, C> {
    pub const fn new(writer: W, reader: R, control: C) -> Self {
        Self {
            output: Output {
                writer,
                abandoned: false,
                line_open: false,
            },
            reader,
            control,
            discard_at: None,
        }
    }

    pub fn reader(&mut self) -> &mut R {
        &mut self.reader
    }

    /// Carries out requests until the connection closes, with a call of `after` after each one.
    pub async fn serve<H: Hardware, S: StorageManager + Send>(
        &mut self,
        commands: &mut CommandInterface<H, S>,
        mut after: impl AsyncFnMut(&mut H),
    ) {
        let mut requests = RequestReader::default();
        let mut packet = [0; PACKET_SIZE];
        while let Ok(length) = self
            .receive(&mut packet, &mut requests, &mut commands.last)
            .await
        {
            for byte in &packet[..length] {
                let Some(request) = requests.push(*byte) else {
                    continue;
                };
                let reopened = self.carry_out(request, commands).await;
                after(&mut commands.hardware).await;
                if reopened {
                    // The rest of the packet is from before that too
                    requests.clear();
                    commands.last = LastRequest::default();
                    break;
                }
            }
        }
    }

    /// Waits for the next packet, and gives its length. If a program opens or closes the port, removes an unfinished
    /// request and forgets the last one, so that the next program can use the same request.
    async fn receive(
        &mut self,
        packet: &mut [u8; PACKET_SIZE],
        requests: &mut RequestReader,
        last: &mut LastRequest,
    ) -> Result<usize, Closed> {
        self.output.abandoned = false;
        loop {
            let discard_at = self.discard_at;
            let received = async {
                if let Some(at) = discard_at {
                    Timer::at(at).await;
                }
                self.reader.read(packet).await
            };
            // Looks at the first one first
            match select(self.control.reopened(), received).await {
                Either::First(()) => {
                    requests.clear();
                    *last = LastRequest::default();
                    self.discard_at = discard_time(&mut self.reader);
                }
                Either::Second(received) => {
                    if self.discard_at.take().is_none() || received.is_err() {
                        return received;
                    }
                }
            }
        }
    }

    /// Carries out a request to its end. If a program opens or closes the port before that, nobody waits for the rest of
    /// the reply, and the next program could take it for its own. It is then not sent, and the result is true.
    async fn carry_out<H: Hardware, S: StorageManager + Send>(
        &mut self,
        request: &str,
        commands: &mut CommandInterface<H, S>,
    ) -> bool {
        let reopened = Cell::new(false);
        let watch = async {
            loop {
                self.control.reopened().await;
                reopened.set(true);
                // Now, because a packet that arrives later is from the next program
                self.discard_at = discard_time(&mut self.reader);
            }
        };
        let mut replies = Replies {
            output: &mut self.output,
            reopened: &reopened,
        };
        // Looks at the first one first, so that no reply is sent after the port was opened or closed
        let _: Either<(), ()> = select(watch, commands.handle(request, &mut replies)).await;
        reopened.get()
    }
}

/// For when a program has just opened or closed the port.
fn discard_time(reader: &mut impl PacketReader) -> Option<Instant> {
    reader.is_waiting().then(|| Instant::now() + CLOSE_LIMIT)
}

struct Output<W> {
    writer: W,
    /// The computer stopped reading during this reply
    abandoned: bool,
    /// The last packet that was sent ends in the middle of a line
    line_open: bool,
}

/// Sends the reply to one request.
struct Replies<'a, W> {
    output: &'a mut Output<W>,
    /// A program has opened or closed the port since the request
    reopened: &'a Cell<bool>,
}

impl<W: PacketWriter> Replies<'_, W> {
    async fn send_packet(&mut self, packet: &[u8]) {
        let output = &mut *self.output;
        // Needs no waker, because the same task sets it
        let reopened = poll_fn(|_| {
            if self.reopened.get() {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        });
        if output.abandoned {
            return;
        }
        // Looks at the first one first
        let sent = select(reopened, output.writer.write(packet));
        let sent = with_timeout(SEND_LIMIT, sent).await;
        output.abandoned = !matches!(sent, Ok(Either::Second(Ok(()))));
        if !output.abandoned
            && let Some(last) = packet.last()
        {
            output.line_open = *last != b'\n';
        }
    }
}

impl<W: PacketWriter> Connection for Replies<'_, W> {
    async fn send(&mut self, bytes: &[u8]) {
        if self.output.line_open {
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
