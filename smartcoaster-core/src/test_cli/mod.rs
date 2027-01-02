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

//! The test command interface: a text interface to operate the coaster's inputs and read its state. The verification
//! plan describes it in section 4. The simulated coaster and the test image use the same code. It is never in a release.

mod commands;
mod fill;
mod inject;
mod log_counter;
mod observe;
mod packets;
mod protocol;
mod readings;
mod status;

pub use commands::{
    Channels, CommandInterface, Drive, Hardware, LastRequest, Line, Memory, StackUse, layout_number,
};
pub use fill::LogFiller;
pub use inject::{TestClock, TestGauge, WeightControl};
pub use log_counter::LogCounter;
pub use observe::{LedFrames, LedMirror, RecordedLeds, TaskWatch};
pub use packets::{Closed, PACKET_SIZE, PacketConnection, PacketReader, PacketWriter, PortControl};
pub use protocol::{
    Connection, MAX_REPLY, MAX_REQUEST, Reply, RequestReader, format_request, parse_reply,
};
pub use readings::{KEPT_READINGS, ReadingLog, ScaleReading, TimedClock};
pub use status::{Observer, Status};
