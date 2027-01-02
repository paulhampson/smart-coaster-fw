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

use core::cell::{RefCell, RefMut};
use core::convert::Infallible;
use core::future::poll_fn;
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
    Channels, Closed, CommandInterface, Connection, Drive, Hardware, LastRequest, LedFrames,
    LedMirror, Line, LogCounter, LogFiller, MAX_REQUEST, Memory, Observer, PACKET_SIZE,
    PacketConnection, PacketReader, PacketWriter, PortControl, ReadingLog, RecordedLeds, Reply,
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
static FILLER: LogFiller = LogFiller::new();
static READINGS: ReadingLog = ReadingLog::new();
static LOG_COUNTER: LogCounter = LogCounter::new();
static CLOCK_FAULT: AtomicBool = AtomicBool::new(false);
static OBSERVER: Observer = Observer::new();
static APPLICATION_CHANNEL: ApplicationChannel = PubSubChannel::new();
static DRINK_MONITOR_CHANNEL: DrinkMonitorChannel = PubSubChannel::new();
static INPUT_CHANNEL: HmiChannel = PubSubChannel::new();
static UI_ACTION_CHANNEL: UiActionChannel = PubSubChannel::new();
static WEIGHT_CHANNEL: WeightChannel = PubSubChannel::new();
static WEIGHT_REQUEST_CHANNEL: WeightRequestChannel = PubSubChannel::new();

static BUILD_INFO: BuildInfo = BuildInfo {
    package_version: "2026.2.0",
    bootloader_version: None,
    version: "1.2.3",
    repository: "",
    license: "",
    git_tags: None,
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

    fn led_frames(&self) -> LedFrames {
        unimplemented!()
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
            readings: &READINGS,
            filler: &FILLER,
            log_counter: &LOG_COUNTER,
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

/// On the coaster, the command interface has a higher priority than the display. Going through the history would hold up
/// a write to the display for too long.
#[test]
#[req("SYS-09")]
fn the_history_is_cleared_in_the_executor_of_the_storage_task() {
    let _turn = take_turn();
    let mut commands = Commands::new([false, false]);
    let log = StoredLogConfig {
        storage_range: Range::default(),
        allow_overwrite_old: true,
    };
    let mut sent = Sent::default();
    let mut clear = Box::pin(commands.0.handle("1 log clear", &mut sent));
    let mut storage_executor = pin!(FILLER.run(&STORAGE, &log));
    let mut context = Context::from_waker(Waker::noop());

    for _ in 0..100 {
        assert!(
            clear.as_mut().poll(&mut context).is_pending(),
            "the command did the work itself"
        );
        MockDriver::get().advance(Duration::from_millis(1));
    }
    assert!(storage_executor.as_mut().poll(&mut context).is_pending());
    assert!(clear.as_mut().poll(&mut context).is_ready());
    drop(clear);
    // The storage is not set up in this test. Its error shows that the clear was tried, and reaches the computer
    let (_, reply) = parse_reply(sent.0.trim_end()).expect("a whole line");
    assert!(matches!(reply, Reply::Failed("storage")), "{}", sent.0);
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
#[req("SYS-09", "LED-03")]
fn recorded_leds_count_the_updates_and_the_late_ones() {
    struct Nothing;

    impl LedOutput<1> for Nothing {
        async fn write(&mut self, _: &[RGB8; 1]) {}
    }

    static MIRROR: LedMirror<1> = LedMirror::new();
    let _turn = take_turn();
    assert_eq!(MIRROR.frames().number, 0);
    let mut leds = RecordedLeds {
        leds: Nothing,
        mirror: &MIRROR,
    };
    // The first one cannot be late, however long it took
    for (number, us_later, late) in [
        (1, 50_000, 0),
        (2, 4_167, 0),
        (3, 10_000, 0),
        (4, 10_001, 1),
        (5, 4_167, 1),
        // Ends at a whole millisecond, which the other tests need
        (6, 900_665, 2),
    ] {
        MockDriver::get().advance(Duration::from_micros(us_later));
        run(leds.write(&[RGB8::new(1, 1, 1)]));
        let expected = LedFrames {
            number,
            last: Instant::now(),
            late,
        };
        assert_eq!(MIRROR.frames(), expected);
    }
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

/// What the computer does with the port.
enum Computer {
    Sends(&'static str),
    /// Opens or closes the port. What it had not sent yet is lost a moment later
    Opens,
}

/// Does one thing after the other, with time for the coaster to answer.
fn paced(actions: impl IntoIterator<Item = Computer>) -> Vec<(u64, Computer)> {
    (0..).step_by(100).zip(actions).collect()
}

/// How long a computer needs to throw away what it had not sent when a program closes the port.
const COMPUTER_CLOSES: Duration = Duration::from_millis(5);

/// A port with room for one packet in each direction, as USB has.
#[derive(Default)]
struct Wire {
    /// Each with the time at which it happens
    computer: VecDeque<(Instant, Computer)>,
    /// Packets that the computer sends as soon as there is room
    unsent: VecDeque<&'static str>,
    unsent_lost_at: Option<Instant>,
    /// The packet that the coaster has not read yet
    received: Option<&'static str>,
    reopened: bool,
    /// The computer reads this many packets, and then none until `reads` is set again
    reads: usize,
    waiting: Option<Vec<u8>>,
    read: String,
}

impl Wire {
    /// Does what the computer has done by now.
    fn catch_up(&mut self) {
        let now = Instant::now();
        self.fill();
        if self.unsent_lost_at.is_some_and(|at| at <= now) {
            self.unsent.clear();
            self.unsent_lost_at = None;
        }
        while let Some((_, action)) = self.computer.pop_front_if(|(at, _)| *at <= now) {
            match action {
                Computer::Sends(text) => self.unsent.push_back(text),
                Computer::Opens => {
                    self.reopened = true;
                    self.unsent_lost_at = Some(now + COMPUTER_CLOSES);
                }
            }
            self.fill();
        }
        if self.reads > 0
            && let Some(packet) = self.waiting.take()
        {
            self.reads -= 1;
            self.read.push_str(std::str::from_utf8(&packet).unwrap());
        }
    }

    fn fill(&mut self) {
        if self.received.is_none() {
            self.received = self.unsent.pop_front();
        }
    }
}

struct FakePort(RefCell<Wire>);

impl FakePort {
    fn new(computer: impl IntoIterator<Item = (u64, Computer)>, reads: usize) -> Self {
        let port = Self(RefCell::new(Wire {
            reads,
            ..Default::default()
        }));
        port.then(computer);
        port
    }

    /// Adds what the computer does, with the time from now in milliseconds.
    fn then(&self, computer: impl IntoIterator<Item = (u64, Computer)>) {
        let now = Instant::now();
        let actions = computer
            .into_iter()
            .map(|(after, action)| (now + Duration::from_millis(after), action));
        self.wire().computer.extend(actions);
    }

    fn wire(&self) -> RefMut<'_, Wire> {
        let mut wire = self.0.borrow_mut();
        wire.catch_up();
        wire
    }

    fn read(&self) -> String {
        self.wire().read.clone()
    }

    async fn write_packet(&self, packet: &[u8]) {
        assert!(packet.len() <= PACKET_SIZE);
        poll_fn(|_| {
            let mut wire = self.wire();
            if wire.waiting.is_some() {
                return Poll::Pending;
            }
            wire.waiting = Some(packet.into());
            Poll::Ready(())
        })
        .await;
        self.wire();
    }

    async fn read_packet(&self, packet: &mut [u8; PACKET_SIZE]) -> Result<usize, Closed> {
        poll_fn(|_| {
            let mut wire = self.wire();
            if let Some(text) = wire.received.take() {
                packet[..text.len()].copy_from_slice(text.as_bytes());
                Poll::Ready(Ok(text.len()))
            } else if wire.computer.is_empty() && wire.unsent.is_empty() {
                Poll::Ready(Err(Closed))
            } else {
                Poll::Pending
            }
        })
        .await
    }

    async fn wait_reopened(&self) {
        poll_fn(|_| {
            if std::mem::take(&mut self.wire().reopened) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await
    }
}

impl PacketWriter for &FakePort {
    async fn write(&mut self, packet: &[u8]) -> Result<(), Closed> {
        self.write_packet(packet).await;
        Ok(())
    }
}

impl PacketReader for &FakePort {
    async fn read(&mut self, packet: &mut [u8; PACKET_SIZE]) -> Result<usize, Closed> {
        self.read_packet(packet).await
    }

    fn is_waiting(&mut self) -> bool {
        self.wire().received.is_some()
    }
}

impl PortControl for &FakePort {
    async fn reopened(&self) {
        self.wait_reopened().await;
    }
}

type FakeConnection<'a> = PacketConnection<&'a FakePort, &'a FakePort, &'a FakePort>;

fn connect(port: &FakePort) -> FakeConnection<'_> {
    PacketConnection::new(port, port, port)
}

/// Carries out requests as the test image does, until the computer does nothing more.
#[track_caller]
fn serve(connection: &mut FakeConnection, commands: &mut Commands) {
    run(connection.serve(&mut commands.0));
}

#[test]
#[req("SYS-09")]
fn an_unfinished_request_does_not_reach_the_next_program() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    // From a program that looks for modems, and from one that was stopped
    for unfinished in ["AT\r", "5 sta"] {
        let computer = [
            Opens,
            Sends(unfinished),
            Opens,
            Opens,
            Sends("6 m"),
            Sends("em\n"),
        ];
        let port = FakePort::new(paced(computer), usize::MAX);
        let mut connection = connect(&port);
        serve(&mut connection, &mut Commands::new([false, false]));
        let read = port.read();
        let replies: Vec<_> = read.lines().map(parse_reply).collect();
        assert_eq!(replies.len(), 3, "{unfinished:?}: {read:?}");
        assert_eq!(replies[2], Some((6, Reply::Done)));
    }
}

/// The replies to what the computer does, and what the button was made to do.
fn use_button(computer: impl IntoIterator<Item = (u64, Computer)>) -> (String, Vec<Drive>) {
    let port = FakePort::new(computer, usize::MAX);
    let mut commands = Commands::new([false, false]);
    serve(&mut connect(&port), &mut commands);
    let drives = commands.0.hardware.drives.iter();
    (port.read(), drives.map(|(_, to)| *to).collect())
}

#[test]
#[req("SYS-09")]
fn the_next_program_can_use_the_same_request() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let request = "1 btn press\n";
    let (read, drives) = use_button(paced([Opens, Sends(request), Opens, Opens, Sends(request)]));
    assert_eq!(drives, [Low, Low]);
    let replies: Vec<_> = read.lines().map(parse_reply).collect();
    assert_eq!(replies, [Some((1, Reply::Done)), Some((1, Reply::Done))]);
}

#[test]
#[req("SYS-09")]
fn a_program_that_repeats_a_request_does_not_carry_it_out_twice() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let request = "1 btn press\n";
    let (read, drives) = use_button(paced([Opens, Sends(request), Sends(request)]));
    assert_eq!(drives, [Low]);
    let replies: Vec<_> = read.lines().map(parse_reply).collect();
    assert_eq!(replies, [Some((1, Reply::Done)), Some((1, Reply::Done))]);

    // While the first one is still being carried out
    let request = "1 btn hold 5000\n";
    let (read, drives) = use_button([
        (0, Opens),
        (10, Sends(request)),
        (1010, Sends(request)),
        (2010, Sends(request)),
    ]);
    assert_eq!(drives, [Low, LetGo]);
    let replies: Vec<_> = read.lines().map(parse_reply).collect();
    assert_eq!(replies, [const { Some((1, Reply::Done)) }; 3]);
}

#[test]
#[req("SYS-09")]
fn what_a_program_sent_ahead_is_not_carried_out_after_it_closed_the_port() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let request = "1 btn hold 5000\n";
    // The port is closed long before the command ends (at 5060), just before, and at its end
    for closes in [3010, 5059, 5060] {
        let (read, drives) = use_button([
            (0, Opens),
            (10, Sends(request)),
            // No reply within a second. The second of these finds no room
            (1010, Sends(request)),
            (2010, Sends(request)),
            (closes, Opens),
        ]);
        assert_eq!(drives, [Low, LetGo], "closed at {closes}");
        assert_eq!(read, "", "closed at {closes}");
    }
}

#[test]
#[req("SYS-09")]
fn a_program_that_starts_during_a_command_gets_only_its_own_replies() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let request = "1 btn hold 5000\n";
    // The same request, or a part of one, is waiting when the next program opens the port
    for ahead in [Some(request), Some("5 sta"), None] {
        let mut computer = vec![(0, Opens), (10, Sends(request))];
        computer.extend(ahead.map(|ahead| (1010, Sends(ahead))));
        computer.extend([(3010, Opens), (4000, Opens), (4001, Opens)]);
        computer.push((4010, Sends(request)));
        let (read, drives) = use_button(computer);
        assert_eq!(drives, [Low, LetGo, Low, LetGo], "{ahead:?}");
        let replies: Vec<_> = read.lines().map(parse_reply).collect();
        assert_eq!(replies, [Some((1, Reply::Done))], "{ahead:?}");
    }
}

#[test]
#[req("SYS-09")]
fn the_rest_of_a_packet_is_not_carried_out_after_the_port_closed() {
    use Computer::{Opens, Sends};
    let _turn = take_turn();
    let (read, drives) = use_button([
        (0, Opens),
        (10, Sends("1 btn hold 500\n2 btn press\n3 m")),
        (100, Opens),
        (200, Opens),
        (300, Sends("4 btn release\n")),
    ]);
    assert_eq!(drives, [Low, LetGo, LetGo]);
    let replies: Vec<_> = read.lines().map(parse_reply).collect();
    assert_eq!(replies, [Some((4, Reply::Done))]);
}

#[test]
#[req("SYS-09")]
fn a_reply_that_was_cut_off_does_not_damage_the_next() {
    let _turn = take_turn();
    // The computer reads the middle of the first line, which takes three packets
    let port = FakePort::new([(0, Computer::Sends("7 display dump\n"))], 1);
    let mut connection = connect(&port);
    let mut commands = Commands::new([false, false]);
    let started = Instant::now();
    serve(&mut connection, &mut commands);
    // The coaster waits once, not for each packet
    assert!(started.elapsed() < Duration::from_millis(600));

    port.wire().reads = usize::MAX;
    port.then([(0, Computer::Sends("8 mem\n"))]);
    serve(&mut connection, &mut commands);
    let read = port.read();
    let lines: Vec<_> = read.lines().map(parse_reply).collect();
    let [cut, .., done] = lines.as_slice() else {
        panic!("{read:?}")
    };
    assert_eq!(lines.len(), 4, "{read:?}");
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
    let requests = Computer::Sends("7 display dump\n8 mem\n");
    let port = FakePort::new([(0, requests)], usize::MAX);
    serve(&mut connect(&port), &mut Commands::new([false, false]));
    let read = port.read();
    assert!(read.lines().all(|line| parse_reply(line).is_some()));
    assert_eq!(read.lines().count(), 20);
}
