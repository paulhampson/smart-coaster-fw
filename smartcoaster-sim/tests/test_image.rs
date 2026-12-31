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

//! SIM-CLI, in part: the pieces of the command interface that the test image needs, without a whole coaster.

use core::convert::Infallible;
use core::ops::Range;
use core::pin::pin;
use core::sync::atomic::{AtomicBool, Ordering};
use core::task::{Context, Poll, Waker};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::{Duration, Instant, MockDriver, Timer};
use embedded_storage_async::nor_flash::{ErrorType, NorFlash, ReadNorFlash};
use smart_leds::RGB8;
use smartcoaster_core::application::messaging::ApplicationChannel;
use smartcoaster_core::drink_monitor::messaging::DrinkMonitorChannel;
use smartcoaster_core::hmi::display_recorder::DisplayMirror;
use smartcoaster_core::hmi::messaging::{HmiChannel, UiActionChannel};
use smartcoaster_core::hmi::screens::settings_screens::about::BuildInfo;
use smartcoaster_core::led::led_control::LedOutput;
use smartcoaster_core::rtc::accessor::RtcAccessor;
use smartcoaster_core::storage::storage_manager::{
    StorageManagerSequentialStorage, StoredLogConfig,
};
use smartcoaster_core::test_cli::{
    Channels, Closed, CommandInterface, Connection, Drive, Hardware, LastRequest, LedMirror, Line,
    MAX_REQUEST, Memory, Observer, PACKET_SIZE, PacketConnection, PacketPort, RecordedLeds, Reply,
    RequestReader, StackUse, TaskWatch, WeightControl, parse_reply,
};
use smartcoaster_core::weight::messaging::{WeightChannel, WeightRequestChannel};
use smartcoaster_test_macros::req;
use std::collections::VecDeque;
use std::sync::MutexGuard;

/// Flash that is never reached, because the storage is never set up.
struct NoFlash;

impl ErrorType for NoFlash {
    type Error = Infallible;
}

impl ReadNorFlash for NoFlash {
    const READ_SIZE: usize = 1;

    async fn read(&mut self, _offset: u32, _bytes: &mut [u8]) -> Result<(), Infallible> {
        unreachable!()
    }

    fn capacity(&self) -> usize {
        unreachable!()
    }
}

impl NorFlash for NoFlash {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = 4096;

    async fn erase(&mut self, _from: u32, _to: u32) -> Result<(), Infallible> {
        unreachable!()
    }

    async fn write(&mut self, _offset: u32, _bytes: &[u8]) -> Result<(), Infallible> {
        unreachable!()
    }
}

type Storage = StorageManagerSequentialStorage<NoFlash>;

static STORAGE: Mutex<CriticalSectionRawMutex, Storage> = Mutex::new(Storage::new());
static DISPLAY: DisplayMirror = DisplayMirror::new();
static WEIGHT: WeightControl = WeightControl::new();
static CLOCK_FAULT: AtomicBool = AtomicBool::new(false);
static OBSERVER: Observer = Observer::new();
static APPLICATION_CHANNEL: ApplicationChannel = PubSubChannel::new();
static DRINK_MONITOR_CHANNEL: DrinkMonitorChannel = PubSubChannel::new();
static INPUT_CHANNEL: HmiChannel = PubSubChannel::new();
static UI_ACTION_CHANNEL: UiActionChannel = PubSubChannel::new();
static WEIGHT_CHANNEL: WeightChannel = PubSubChannel::new();
static WEIGHT_REQUEST_CHANNEL: WeightRequestChannel = PubSubChannel::new();

static BUILD_INFO: BuildInfo = BuildInfo {
    name: "test",
    version: "1.2.3",
    repository: "",
    license: "",
    git_version: None,
    git_commit_hash_short: None,
    git_dirty: None,
};

/// The clock belongs to the whole program, so the tests take turns.
fn take_turn() -> MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|failed| failed.into_inner())
}

/// Runs a future on the virtual clock.
#[track_caller]
fn run<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    for _ in 0..60_000 {
        if let Poll::Ready(output) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return output;
        }
        MockDriver::get().advance(Duration::from_millis(1));
    }
    panic!("it did not end within a minute");
}

/// A knob whose contacts rest as `resting` says, clock line first.
struct Knob {
    resting: [bool; 2],
    drives: Vec<(Line, Drive)>,
}

impl Hardware for Knob {
    const BUILD: &str = "test";
    const PCB: &str = "1";

    fn drive(&mut self, line: Line, to: Drive) {
        self.drives.push((line, to));
    }

    fn is_low(&self, line: Line) -> bool {
        match line {
            Line::EncoderClk => self.resting[0],
            Line::EncoderDt => self.resting[1],
            Line::Button => false,
        }
    }

    fn leds(&self) -> [RGB8; 12] {
        [RGB8::default(); 12]
    }

    fn memory(&self) -> Memory {
        Memory {
            heap_used: 1,
            heap_peak: 2,
            heap_size: 3,
            stack: Some(StackUse { peak: 4, size: 5 }),
        }
    }

    fn tasks(&self, _each: impl FnMut(&'static str, Instant)) {}

    fn reset(&mut self) {}
}

#[derive(Default)]
struct Sent(String);

impl Connection for Sent {
    async fn send(&mut self, bytes: &[u8]) {
        self.0.push_str(std::str::from_utf8(bytes).unwrap());
    }
}

struct Commands(CommandInterface<Knob, Storage>);

impl Commands {
    fn new(resting: [bool; 2]) -> Self {
        Self(CommandInterface {
            hardware: Knob {
                resting,
                drives: Vec::new(),
            },
            storage: &STORAGE,
            log: StoredLogConfig {
                storage_range: Range::default(),
                allow_overwrite_old: true,
            },
            display: &DISPLAY,
            weight: &WEIGHT,
            clock_fault: &CLOCK_FAULT,
            observer: &OBSERVER,
            channels: Channels {
                application: &APPLICATION_CHANNEL,
                drink_monitor: &DRINK_MONITOR_CHANNEL,
                input: &INPUT_CHANNEL,
                ui_action: &UI_ACTION_CHANNEL,
                weight: &WEIGHT_CHANNEL,
                weight_request: &WEIGHT_REQUEST_CHANNEL,
            },
            build_info: &BUILD_INFO,
            clock: RtcAccessor::new().unwrap(),
            last: LastRequest::default(),
            encoder: None,
        })
    }

    /// The text of each data line, and how the reply ended.
    #[track_caller]
    fn send(&mut self, request: &str) -> (Vec<String>, Result<(), String>) {
        let mut sent = Sent::default();
        run(self.0.handle(request, &mut sent));
        let mut data = Vec::new();
        for line in sent.0.lines() {
            match parse_reply(line).expect("a whole line").1 {
                Reply::Data(text) => data.push(text.into()),
                Reply::Done => return (data, Ok(())),
                Reply::Failed(reason) => return (data, Err(reason.into())),
            }
        }
        panic!("no final line in {:?}", sent.0);
    }

    /// Turns the encoder, and gives what that did to its lines.
    #[track_caller]
    fn turn(&mut self, request: &str) -> Vec<(Line, Drive)> {
        assert_eq!(self.send(request), (vec![], Ok(())));
        std::mem::take(&mut self.0.hardware.drives)
    }
}

use Drive::{High, LetGo, Low};
use Line::{EncoderClk as Clk, EncoderDt as Dt};

#[test]
#[req("SYS-09")]
fn an_encoder_that_rests_with_closed_contacts_can_be_turned() {
    let _turn = take_turn();
    let mut commands = Commands::new([true, true]);
    let expected = [
        // Taking the lines over changes nothing
        (Clk, Low),
        (Dt, Low),
        // Clockwise: the clock line is first
        (Clk, High),
        (Dt, High),
        (Clk, Low),
        (Dt, Low),
        (Clk, LetGo),
        (Dt, LetGo),
    ];
    assert_eq!(commands.turn("1 enc 2"), expected);
}

#[test]
#[req("SYS-09")]
fn an_encoder_is_let_go_only_when_that_adds_no_step() {
    let _turn = take_turn();
    let mut commands = Commands::new([false, false]);
    let expected = [(Clk, High), (Dt, High), (Clk, Low), (Dt, Low)];
    assert_eq!(commands.turn("1 enc 1"), expected);
    // Anticlockwise: the data line is first
    let expected = [
        (Clk, Low),
        (Dt, Low),
        (Dt, High),
        (Clk, High),
        (Clk, LetGo),
        (Dt, LetGo),
    ];
    assert_eq!(commands.turn("2 enc -1"), expected);
}

#[test]
#[req("SYS-09")]
fn a_refused_turn_leaves_the_encoder_alone() {
    let _turn = take_turn();
    let mut commands = Commands::new([true, true]);
    for request in ["1 enc x", "2 enc 1 0", "3 enc 1 51", "4 enc 1 x"] {
        assert_eq!(
            commands.send(request),
            (vec![], Err("bad-argument".into())),
            "{request}"
        );
    }
    assert_eq!(commands.0.hardware.drives, []);
}

#[test]
#[req("SYS-09")]
fn status_answers_when_the_storage_does_not() {
    let _turn = take_turn();
    let mut commands = Commands::new([false, false]);
    // Not set up yet
    let started = Instant::now();
    let (data, result) = commands.send("1 status");
    assert_eq!(result, Ok(()));
    assert_eq!(
        data[0],
        "state=Startup substate=WaitingForActivity layout=-"
    );
    assert!(started.elapsed() < Duration::from_secs(1));

    // In use by a task that is stuck
    let _held = STORAGE.try_lock().unwrap();
    let started = Instant::now();
    let (data, result) = commands.send("2 status");
    assert_eq!(result, Ok(()));
    assert!(data[0].ends_with(" layout=-"), "{data:?}");
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
#[req("SYS-09")]
fn mem_gives_the_size_of_the_stack() {
    let _turn = take_turn();
    let (data, result) = Commands::new([false, false]).send("1 mem");
    assert_eq!(result, Ok(()));
    let expected = [
        "heap-used=1 heap-peak=2 heap-size=3",
        "stack-peak=4 stack-size=5",
    ];
    assert_eq!(data, expected);
}

/// The requests in some bytes that arrive one after the other.
fn requests(bytes: &[u8]) -> Vec<String> {
    let mut reader = RequestReader::default();
    let requests = bytes
        .iter()
        .filter_map(|byte| reader.push(*byte).map(String::from));
    requests.collect()
}

#[test]
#[req("SYS-09")]
fn requests_are_put_together_from_bytes() {
    assert_eq!(
        requests(b"1 version\n2 status\r\n3 mem"),
        ["1 version", "2 status\r"]
    );
    // Not text. The next request is not affected
    assert_eq!(requests(b"1 \xFF\xFE\n2 mem\n"), ["2 mem"]);
}

#[test]
#[req("SYS-09")]
fn a_request_that_is_too_long_is_refused_and_does_not_affect_the_next() {
    let _turn = take_turn();
    let mut commands = Commands::new([false, false]);
    // Spaces do not count towards the length, so a cut in the middle of them must not hide it
    for filling in ["x", " "] {
        let long = format!("1 btn press{}y\n2 mem\n", filling.repeat(3 * MAX_REQUEST));
        let requests = requests(long.as_bytes());
        assert_eq!(requests.len(), 2);
        assert_eq!(
            commands.send(&requests[0]),
            (vec![], Err("too-long".into()))
        );
        assert_eq!(commands.0.hardware.drives, []);
        assert_eq!(requests[1], "2 mem");
    }

    let longest = format!("1 {}", "x".repeat(MAX_REQUEST - 2));
    assert_eq!(requests(format!("{longest}\n").as_bytes()), [longest]);
}

#[test]
#[req("SYS-09")]
fn recorded_leds_pass_the_colours_on() {
    struct Ring<'a>(&'a mut Vec<[RGB8; 2]>);

    impl LedOutput<2> for Ring<'_> {
        async fn write(&mut self, colours: &[RGB8; 2]) {
            self.0.push(*colours);
        }
    }

    static MIRROR: LedMirror<2> = LedMirror::new();
    assert_eq!(MIRROR.colours(), [RGB8::new(0, 0, 0); 2]);
    let colours = [RGB8::new(1, 2, 3), RGB8::new(4, 5, 6)];
    let mut written = Vec::new();
    let mut leds = RecordedLeds {
        leds: Ring(&mut written),
        mirror: &MIRROR,
    };
    run(leds.write(&colours));
    assert_eq!(written, [colours]);
    assert_eq!(MIRROR.colours(), colours);
}

#[test]
#[req("SYS-09")]
fn a_watched_task_shows_when_it_last_ran() {
    let _turn = take_turn();
    let watch = TaskWatch::new("example");
    assert_eq!(watch.name, "example");
    let started = Instant::now();
    let done = AtomicBool::new(false);
    let output = run(watch.watch(async {
        Timer::after(Duration::from_millis(300)).await;
        done.store(true, Ordering::Relaxed);
        7
    }));
    assert_eq!(output, 7);
    assert!(done.load(Ordering::Relaxed));
    assert_eq!(watch.last_run(), started + Duration::from_millis(300));
    MockDriver::get().advance(Duration::from_millis(50));
    assert_eq!(watch.last_run().elapsed(), Duration::from_millis(50));
}

/// What the computer does with the port, in this order.
enum Computer {
    Sends(&'static str),
    /// Opens or closes the port
    Opens,
}

/// A port with room for one packet that the computer has not collected yet, as USB has.
#[derive(Default)]
struct FakePort {
    computer: VecDeque<Computer>,
    /// The computer reads this many packets, and then none until `reads` is set again
    reads: usize,
    waiting: Option<Vec<u8>>,
    read: String,
}

impl FakePort {
    fn collect(&mut self) {
        if self.reads > 0
            && let Some(packet) = self.waiting.take()
        {
            self.reads -= 1;
            self.read.push_str(std::str::from_utf8(&packet).unwrap());
        }
    }
}

impl PacketPort for &mut FakePort {
    async fn write(&mut self, packet: &[u8]) -> Result<(), Closed> {
        assert!(packet.len() <= PACKET_SIZE);
        self.collect();
        while self.waiting.is_some() {
            Timer::after(Duration::from_millis(1)).await;
        }
        self.waiting = Some(packet.into());
        self.collect();
        Ok(())
    }

    fn incoming(
        &mut self,
        packet: &mut [u8; PACKET_SIZE],
    ) -> (
        impl Future<Output = ()>,
        impl Future<Output = Result<usize, Closed>>,
    ) {
        let opens = self
            .computer
            .pop_front_if(|next| matches!(next, Computer::Opens));
        let computer = &mut self.computer;
        let opened = async move {
            if opens.is_none() {
                std::future::pending::<()>().await;
            }
        };
        let received = async move {
            match computer.pop_front() {
                Some(Computer::Sends(text)) => {
                    packet[..text.len()].copy_from_slice(text.as_bytes());
                    Ok(text.len())
                }
                _ => Err(Closed),
            }
        };
        (opened, received)
    }
}

/// Carries out requests as the test image does, until the computer does nothing more.
#[track_caller]
fn serve(connection: &mut PacketConnection<&mut FakePort>, commands: &mut Commands) {
    run(async {
        let mut requests = RequestReader::default();
        let mut packet = [0; PACKET_SIZE];
        while let Ok(length) = connection
            .receive(&mut packet, &mut requests, &mut commands.0.last)
            .await
        {
            for byte in &packet[..length] {
                if let Some(request) = requests.push(*byte) {
                    commands.0.handle(request, connection).await;
                }
            }
        }
    });
}

#[test]
#[req("SYS-09")]
fn an_unfinished_request_does_not_reach_the_next_program() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    // From a program that looks for modems, and from one that was stopped
    for unfinished in ["AT\r", "5 sta"] {
        let mut port = FakePort {
            computer: [
                Opens,
                Sends(unfinished),
                Opens,
                Opens,
                Sends("6 m"),
                Sends("em\n"),
            ]
            .into(),
            reads: usize::MAX,
            ..Default::default()
        };
        let mut connection = PacketConnection::new(&mut port);
        serve(&mut connection, &mut Commands::new([false, false]));
        let replies: Vec<_> = port.read.lines().map(parse_reply).collect();
        assert_eq!(replies.len(), 3, "{unfinished:?}: {:?}", port.read);
        assert_eq!(replies[2], Some((6, Reply::Done)));
    }
}

/// The replies to what the computer does, and what the button was made to do.
fn press_button(computer: impl Into<VecDeque<Computer>>) -> (String, usize) {
    let mut port = FakePort {
        computer: computer.into(),
        reads: usize::MAX,
        ..Default::default()
    };
    let mut commands = Commands::new([false, false]);
    serve(&mut PacketConnection::new(&mut port), &mut commands);
    (port.read, commands.0.hardware.drives.len())
}

#[test]
#[req("SYS-09")]
fn the_next_program_can_use_the_same_request() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let request = "1 btn press\n";
    let (read, presses) = press_button([Opens, Sends(request), Opens, Opens, Sends(request)]);
    assert_eq!(presses, 2);
    let replies: Vec<_> = read.lines().map(parse_reply).collect();
    assert_eq!(replies, [Some((1, Reply::Done)), Some((1, Reply::Done))]);
}

#[test]
#[req("SYS-09")]
fn a_program_that_repeats_a_request_does_not_carry_it_out_twice() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let request = "1 btn press\n";
    let (read, presses) = press_button([Opens, Sends(request), Sends(request)]);
    assert_eq!(presses, 1);
    let replies: Vec<_> = read.lines().map(parse_reply).collect();
    assert_eq!(replies, [Some((1, Reply::Done)), Some((1, Reply::Done))]);
}

#[test]
#[req("SYS-09")]
fn a_reply_that_was_cut_off_does_not_damage_the_next() {
    let _turn = take_turn();
    let mut port = FakePort {
        computer: [Computer::Sends("7 display dump\n")].into(),
        // The middle of the first line, which takes three packets
        reads: 1,
        ..Default::default()
    };
    let mut connection = PacketConnection::new(&mut port);
    let mut commands = Commands::new([false, false]);
    let started = Instant::now();
    serve(&mut connection, &mut commands);
    // The coaster waits once, not for each packet
    assert!(started.elapsed() < Duration::from_millis(600));

    connection.port().reads = usize::MAX;
    connection
        .port()
        .computer
        .push_back(Computer::Sends("8 mem\n"));
    serve(&mut connection, &mut commands);
    let lines: Vec<_> = port.read.lines().map(parse_reply).collect();
    let [cut, .., done] = lines.as_slice() else {
        panic!("{:?}", port.read)
    };
    assert_eq!(lines.len(), 4, "{:?}", port.read);
    assert_eq!(*cut, None);
    assert_eq!(
        lines[1],
        Some((8, Reply::Data("heap-used=1 heap-peak=2 heap-size=3")))
    );
    assert_eq!(*done, Some((8, Reply::Done)));
}

#[test]
#[req("SYS-09")]
fn a_whole_reply_has_no_empty_lines() {
    let _turn = take_turn();
    let mut port = FakePort {
        computer: [Computer::Sends("7 display dump\n8 mem\n")].into(),
        reads: usize::MAX,
        ..Default::default()
    };
    let mut connection = PacketConnection::new(&mut port);
    serve(&mut connection, &mut Commands::new([false, false]));
    assert!(port.read.lines().all(|line| parse_reply(line).is_some()));
    assert_eq!(port.read.lines().count(), 20);
}
