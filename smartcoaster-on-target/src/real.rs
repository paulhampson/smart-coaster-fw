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

//! A real coaster, with a debug probe on its SWD pins and a USB cable.

use crate::bootloader_screen::TASK_DATA;
use crate::device::{Device, Image, Kind, LogLine, Screen, UsbPort};
use crate::log_memory::{Event, ID_WORDS, LogBuffer, Memory, has_written_log};
use crate::log_reader::{Found, LogReader};
use crate::mirror;
use crate::release::{Firmware, PreviousFiles, Release, ReleaseFiles, flash_contents};
use crate::simulated::describe;
use crate::tool::{Announced, Tool, ToolResult};
use crate::update::{ACTIVE, Images, Installed, Updates};
use defmt_decoder::{DecodeError, StreamDecoder, Table};
use object::{Object, ObjectSymbol};
use probe_rs::config::TargetSelector;
use probe_rs::flashing::{
    DownloadOptions, ElfLoader, ElfOptions, FlashLoader, FlashProgress, erase,
};
use probe_rs::probe::list::Lister;
use probe_rs::probe::{DebugProbeSelector, Probe, WireProtocol};
use probe_rs::{Core, MemoryInterface, Permissions, Session, VectorCatchCondition};
use serialport::{SerialPortType, UsbPortInfo};
use smartcoaster_sim::{Commands, Failure, SEND_AGAIN};
use std::fmt::Display;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const CHIP: &str = "RP2040";
const SPEED_KHZ: u32 = 10_000;
/// Flash that is erased before a run: the state of the bootloader, and the settings, the history and the error log
pub const ERASED: [(u64, usize); 2] = [(0x1001_0000, 0x1000), (0x10DF_2000, 0x20_E000)];
/// The settings, which are erased before each test
pub const SETTINGS: (u64, usize) = (0x10FF_E000, 0x2000);
const SECTOR: usize = 0x1000;
const FLASH_ERASED: u32 = 0xFFFF_FFFF;

// The control registers of the pins, and how to work an input with them. Section 6.2 of the verification plan
const ENCODER: [u64; 2] = [0x4001_40BC, 0x4001_40C4];
const ENCODER_LOW: u32 = 0x2002_0005;
const ENCODER_HIGH: u32 = 0x3003_0005;
const BUTTON: u64 = 0x4001_40CC;
const BUTTON_PRESSED: u32 = 0x0000_3205;
const LET_GO: u32 = 0x0000_0005;
const GPIO_IN: u64 = 0xD000_0004;
const ENCODER_BITS: [u32; 2] = [23, 24];
/// Between the two lines of one step
const ENCODER_PAUSE: Duration = Duration::from_millis(2);

const HALT_LIMIT: Duration = Duration::from_secs(1);
const LOG_PERIOD: Duration = Duration::from_millis(5);

/// The USB identity of the test image. The bootloader has the same IDs and another name
const USB_ID: (u16, u16) = (0x1209, 0x4004);
const USB_PRODUCT: &str = "SmartCoaster Test";
/// How long the port may take to appear, and a command to be answered
const USB_LIMIT: Duration = Duration::from_secs(5);
/// The same for a command that uses the history. To clear a full one takes half a minute
const LOG_LIMIT: Duration = Duration::from_secs(60);

fn text(e: impl Display) -> String {
    e.to_string()
}

/// Reads the messages of one of the two firmware images.
struct Decoder {
    name: &'static str,
    /// Before each message
    prefix: &'static str,
    table: &'static Table,
    stream: Box<dyn StreamDecoder>,
    /// Whether there was a message since the coaster was last started or restarted
    has_logged: bool,
}

impl Decoder {
    fn new(name: &'static str, prefix: &'static str, elf: &[u8]) -> Result<Self, String> {
        let table = Table::parse(elf).map_err(|e| format!("the log of the {name}: {e}"))?;
        let table = table.ok_or(format!("the {name} has no log messages"))?;
        // Used until the program ends
        let table: &'static Table = Box::leak(Box::new(table));
        Ok(Self {
            name,
            prefix,
            table,
            stream: table.new_stream_decoder(),
            has_logged: false,
        })
    }

    fn restart(&mut self) {
        self.stream = self.table.new_stream_decoder();
    }

    fn read(&mut self, event: Event, lines: &mut Vec<LogLine>) {
        match event {
            Event::Restarted => {
                self.restart();
                lines.push(LogLine::fault("the coaster restarted"));
            }
            Event::Lost => {
                let line = format!(
                    "the log of the {} is full, so part of it is lost",
                    self.name
                );
                lines.push(LogLine::fault(line));
            }
            Event::Bytes(bytes) => {
                self.stream.received(&bytes);
                self.decode(lines);
            }
        }
    }

    fn decode(&mut self, lines: &mut Vec<LogLine>) {
        loop {
            let frame = match self.stream.decode() {
                Ok(frame) => frame,
                Err(DecodeError::UnexpectedEof) => return,
                Err(DecodeError::Malformed) => {
                    let line = format!("part of the log of the {} is damaged", self.name);
                    lines.push(LogLine::fault(line));
                    // Some encodings cannot find the next message again
                    if !self.table.encoding().can_recover() {
                        self.restart();
                        return;
                    }
                    continue;
                }
            };
            self.has_logged = true;
            let level = frame.level().map_or("print", |level| level.as_str());
            let time = frame.display_timestamp().map_or("-".into(), text);
            let message = frame.display_message().to_string().replace('\n', " ");
            let name = self.prefix;
            lines.push(if level == "error" {
                LogLine::error(format!("{name}{time} {message}"), &message)
            } else {
                LogLine {
                    kind: Kind::Message,
                    text: format!("{} {name}{time} {message}", level.to_uppercase()),
                }
            });
        }
    }
}

/// The address of a static in the firmware.
fn symbol(elf: &[u8], name: &str) -> Result<u32, String> {
    let file = object::File::parse(elf).map_err(text)?;
    let symbol = file.symbols().find(|symbol| symbol.name() == Ok(name));
    let address = symbol
        .ok_or(format!("the ELF file has no {name}"))?
        .address();
    u32::try_from(address).map_err(text)
}

/// The address of the first instruction of the firmware.
fn entry(elf: &[u8]) -> Result<u64, String> {
    let file = object::File::parse(elf).map_err(text)?;
    // The lowest bit is not part of the address. It says that these are Thumb instructions
    Ok(file.entry() & !1)
}

/// Where the data of the bootloader's display task is, in whole words.
fn bootloader_screen(elf: &[u8]) -> Result<(u64, usize), String> {
    let file = object::File::parse(elf).map_err(text)?;
    let is_wanted = |name: object::Result<&str>| name.is_ok_and(|name| name.contains(TASK_DATA));
    let symbol = file.symbols().find(|symbol| is_wanted(symbol.name()));
    let symbol = symbol.ok_or(format!("the bootloader's ELF file has no {TASK_DATA}"))?;
    let start = symbol.address() / 4 * 4;
    let end = symbol.address() + symbol.size();
    Ok((start, (end - start).div_ceil(4) as usize))
}

struct CoreMemory<'a, 'b>(&'a mut Core<'b>);

impl Memory for CoreMemory<'_, '_> {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), String> {
        self.0.read_32(address.into(), words).map_err(text)
    }

    fn write(&mut self, address: u32, word: u32) -> Result<(), String> {
        self::write(self.0, address.into(), word)
    }
}

/// The debug probe. The log thread and the test take turns with it.
struct Swd {
    session: Session,
    /// Where the log of each image is, and its reader
    logs: [(u32, LogBuffer); 2],
    mirror: u64,
    /// Where the bootloader keeps its screen, and how many words that is. Only known for a release
    bootloader_screen: Option<(u64, usize)>,
    reader: LogReader,
    /// Whether each log is that of the image that runs. Other firmware has its log elsewhere, and other messages
    is_readable: [bool; 2],
    /// Words that tell that something has run. Memory keeps them, so they are cleared before each start
    cleared: Vec<(u32, usize)>,
    /// The first instruction of the bootloader that is installed
    bootloader_entry: u64,
}

impl Swd {
    /// For while the command-line tool runs. The bootloader then logs more than its buffer holds, and waits at least 0.1 s
    /// after its last message to the tool before the application starts and uses that memory.
    fn empty_bootloader_log(&mut self, is_emptied: bool) {
        let [(_, bootloader), _] = &mut self.logs;
        bootloader.empty(is_emptied);
    }

    /// Stops the coaster where nothing writes to flash, whatever it runs.
    fn halt(&mut self) -> Result<(), String> {
        self.reader.stop();
        let mut core = self.session.core(0).map_err(text)?;
        core.reset_and_halt(HALT_LIMIT).map_err(text)?;
        Ok(())
    }

    /// Writes these bytes to these addresses, and compares them.
    fn program(&mut self, parts: &[(u64, &[u8])]) -> Result<(), String> {
        let mut loader = self.session.target().flash_loader();
        for (address, bytes) in parts {
            loader.add_data(*address, bytes).map_err(text)?;
        }
        self.commit(loader)
    }

    fn commit(&mut self, loader: FlashLoader) -> Result<(), String> {
        let mut options = DownloadOptions::default();
        options.verify = true;
        loader.commit(&mut self.session, options).map_err(text)
    }

    fn flash(&mut self, files: &Files) -> Result<(), String> {
        match files {
            Files::Built {
                bootloader,
                application,
            } => {
                let mut loader = self.session.target().flash_loader();
                for elf in [bootloader, application] {
                    let format = ElfLoader(ElfOptions::default());
                    loader
                        .load_image(&mut self.session, &mut Cursor::new(elf), format, None)
                        .map_err(text)?;
                }
                self.commit(loader)?;
            }
            Files::Release(files) => {
                self.program(&both(&files.bootloader, &files.application))?;
            }
        }
        self.erase_stored()
    }

    /// Erases all that the coaster has stored, and the state of the bootloader.
    fn erase_stored(&mut self) -> Result<(), String> {
        // Writing blank data would erase too, but takes minutes for the whole history
        for (start, length) in ERASED {
            let end = start + length as u64;
            let progress = &mut FlashProgress::empty();
            erase(&mut self.session, progress, start, end, false).map_err(text)?;
        }
        // Only now, because the probe must not read flash while the chip cannot. That can leave the flash without an
        // answer, even after a reset. `probe_rs::flashing::run_blank_check` does it too
        let mut core = self.session.core(0).map_err(text)?;
        for (start, length) in ERASED {
            // A sector is erased as a whole, and to read all of it takes over a minute
            for sector in (start..).step_by(SECTOR).take(length / SECTOR) {
                let mut words = [0; 16];
                core.read_32(sector, &mut words).map_err(text)?;
                if words != [FLASH_ERASED; 16] {
                    return Err(format!("the flash at {sector:#010x} was not erased"));
                }
            }
        }
        Ok(())
    }

    /// Erases the settings. The processor stays halted.
    fn erase_settings(&mut self) -> Result<(), String> {
        // Not in the middle of a write to flash
        self.halt()?;
        let (start, length) = SETTINGS;
        let (end, progress) = (start + length as u64, &mut FlashProgress::empty());
        erase(&mut self.session, progress, start, end, false).map_err(text)
    }

    /// Gives the time at which the firmware could start to run, and these parts of flash as they were before that: an
    /// address and a size for each.
    fn start(
        &mut self,
        is_button_pressed: bool,
        parts: &[(u32, usize)],
    ) -> Result<(Instant, Vec<Vec<u8>>), String> {
        for (_, log) in &mut self.logs {
            log.forget();
        }
        self.empty_bootloader_log(false);
        self.reader.stop();

        let mut core = self.session.core(0).map_err(text)?;
        core.reset_and_halt(HALT_LIMIT).map_err(text)?;
        // Memory keeps its contents, so an old screen or log could be taken for a new one
        core.write_32(self.mirror, &[mirror::PARTLY_WRITTEN; mirror::WORDS])
            .map_err(text)?;
        for (address, _) in &self.logs {
            core.write_32((*address).into(), &[0; ID_WORDS])
                .map_err(text)?;
        }
        for (address, words) in &self.cleared {
            core.write_32((*address).into(), &vec![0; *words])
                .map_err(text)?;
        }
        core.enable_vector_catch(VectorCatchCondition::HardFault)
            .map_err(text)?;
        if let Some((address, words)) = self.bootloader_screen {
            core.write_32(address, &vec![0; words]).map_err(text)?;
        }
        let read = if parts.is_empty() {
            Vec::new()
        } else {
            read_flash(&mut core, self.bootloader_entry, parts)?
        };
        if is_button_pressed {
            press_from_the_start(&mut core)?;
        }
        core.run().map_err(text)?;
        let started = Instant::now();
        self.reader.start();
        Ok((started, read))
    }

    /// Leaves the coaster running by itself. A restart also makes its log stop waiting for a reader.
    fn let_go(&mut self) -> Result<(), String> {
        self.reader.stop();
        let mut core = self.session.core(0).map_err(text)?;
        core.disable_vector_catch(VectorCatchCondition::HardFault)
            .map_err(text)?;
        core.reset().map_err(text)
    }

    fn write(&mut self, address: u64, word: u32) -> Result<(), String> {
        let mut core = self.session.core(0).map_err(text)?;
        write(&mut core, address, word)
    }

    fn read(&mut self, address: u64) -> Result<u32, String> {
        let mut core = self.session.core(0).map_err(text)?;
        core.read_word_32(address).map_err(text)
    }

    fn bootloader_screen_memory(&mut self) -> Result<Vec<u8>, String> {
        let (address, count) = self
            .bootloader_screen
            .ok_or("the place of the bootloader's screen is not known")?;
        let mut words = vec![0; count];
        let mut core = self.session.core(0).map_err(text)?;
        core.read_32(address, &mut words).map_err(text)?;
        Ok(words.into_iter().flat_map(u32::to_le_bytes).collect())
    }

    fn poll_log(&mut self) {
        let (session, logs) = (&mut self.session, &mut self.logs);
        let is_readable = self.is_readable;
        self.reader
            .poll(|found| look_at_logs(session, logs, is_readable, found));
    }

    fn screen(&mut self) -> Result<Option<Screen>, String> {
        let mut core = self.session.core(0).map_err(text)?;
        let mut words = [0; mirror::WORDS];
        core.read_32(self.mirror, &mut words).map_err(text)?;
        let after = core.read_word_32(self.mirror).map_err(text)?;
        Ok(mirror::screen(&words, after))
    }
}

fn write(core: &mut Core, address: u64, word: u32) -> Result<(), String> {
    core.write_word_32(address, word).map_err(text)?;
    // Otherwise it is held back until the next read, and an input could start late and last no time at all
    core.flush().map_err(text)
}

fn both<'a>(bootloader: &'a Firmware, application: &'a Firmware) -> [(u64, &'a [u8]); 2] {
    [bootloader, application].map(|firmware| (firmware.address, &firmware.bin[..]))
}

/// Reads these parts of flash, just before the bootloader's first instruction. The chip's own start-up code has made flash
/// readable by then, and nothing has written to it yet. Before that code has run, flash reads as zeros.
fn read_flash(
    core: &mut Core,
    bootloader_entry: u64,
    parts: &[(u32, usize)],
) -> Result<Vec<Vec<u8>>, String> {
    core.set_hw_breakpoint(bootloader_entry).map_err(text)?;
    core.run().map_err(text)?;
    let stopped = core.wait_for_core_halted(HALT_LIMIT);
    core.clear_hw_breakpoint(bootloader_entry).map_err(text)?;
    stopped.map_err(|e| format!("the bootloader did not start: {e}"))?;

    let mut read = Vec::new();
    for (address, size) in parts {
        let mut words = vec![0; size.div_ceil(4)];
        core.read_32((*address).into(), &mut words).map_err(text)?;
        let bytes = words.into_iter().flat_map(u32::to_le_bytes);
        read.push(bytes.take(*size).collect());
    }
    Ok(read)
}

/// Lets the firmware run until it sets up the pin of the button, and then presses the button. An earlier press would be
/// undone by that. Section 6.2 of the verification plan describes it.
fn press_from_the_start(core: &mut Core) -> Result<(), String> {
    const DEMCR: u64 = 0xE000_EDFC;
    const DWT_ENABLE: u32 = 1 << 24;
    const DWT_COMPARE: u64 = 0xE000_1020;
    const DWT_MASK: u64 = 0xE000_1024;
    const DWT_FUNCTION: u64 = 0xE000_1028;
    const STOP_ON_WRITE: u32 = 6;

    let demcr = core.read_word_32(DEMCR).map_err(text)?;
    write(core, DEMCR, demcr | DWT_ENABLE)?;
    write(core, DWT_COMPARE, BUTTON as u32)?;
    write(core, DWT_MASK, 0)?;
    write(core, DWT_FUNCTION, STOP_ON_WRITE)?;
    core.run().map_err(text)?;
    let stopped = core.wait_for_core_halted(HALT_LIMIT);
    write(core, DWT_FUNCTION, 0)?;
    stopped.map_err(|e| format!("the bootloader did not set up the button: {e}"))?;
    write(core, BUTTON, BUTTON_PRESSED)
}

/// Gives a fault if the processor has stopped.
fn look_at_logs(
    session: &mut Session,
    logs: &mut [(u32, LogBuffer)],
    is_readable: [bool; 2],
    found: &mut Vec<Found>,
) -> Result<Option<String>, String> {
    let mut core = session.core(0).map_err(text)?;
    // Asked first, so that what the firmware logged before it stopped is still read
    let is_halted = core.core_halted().map_err(text)?;
    for (image, (_, log)) in logs.iter_mut().enumerate() {
        if is_readable[image]
            && let Some(event) = log.poll(&mut CoreMemory(&mut core))?
        {
            found.push(Found::Log(image, event));
        }
    }
    if !is_halted {
        return Ok(None);
    }
    let counter = core.program_counter();
    let address: u32 = core.read_core_reg(counter).map_err(text)?;
    Ok(Some(format!(
        "the processor stopped with a hard fault at {address:#010x}"
    )))
}

/// What to flash.
pub enum Files {
    /// ELF files of the bootloader and the test image
    Built {
        bootloader: Vec<u8>,
        application: Vec<u8>,
    },
    Release(Box<ReleaseFiles>),
}

impl Files {
    pub fn read_built(bootloader: &Path, image: &Path) -> Result<Self, String> {
        let read = |path: &Path| {
            std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
        };
        Ok(Self::Built {
            bootloader: read(bootloader)?,
            application: read(image)?,
        })
    }
}

/// The files for the tests of updates. A test that needs one is not run without it.
#[derive(Default)]
pub struct UpdateFiles {
    pub previous: Option<PreviousFiles>,
    pub loader: Option<PathBuf>,
    /// The ELF file of the application that never confirms that it started
    pub never_confirms: Option<Vec<u8>>,
}

/// What that application has at its `NEVER_CONFIRMS`, followed by the count
const NEVER_CONFIRMS_MARK: u32 = 0x4E43_4E46;

pub struct RealCoaster {
    files: Files,
    update_files: UpdateFiles,
    images: Images,
    /// Where the previous application has its log, and the other one its count
    previous_log: Option<u32>,
    never_confirms_count: Option<u32>,
    tool: Option<Tool>,
    /// The next start brings back the release
    rolls_back: bool,
    swd: Arc<Mutex<Swd>>,
    /// In the same order as the logs
    decoders: [Decoder; 2],
    is_done: Arc<AtomicBool>,
    log_thread: Option<JoinHandle<()>>,
    commands: Option<Commands>,
    started: Instant,
    /// What was logged before a restart, and not given yet
    earlier_log: Vec<LogLine>,
    /// The levels of the two encoder lines, once the test has taken them over
    encoder: Option<[bool; 2]>,
}

impl RealCoaster {
    /// Flashes the coaster, and erases its settings and history.
    pub fn flash(files: Files, update_files: UpdateFiles) -> Result<Self, String> {
        let (bootloader, application) = match &files {
            Files::Built {
                bootloader,
                application,
            } => (bootloader, application),
            Files::Release(files) => (&files.bootloader.elf, &files.application.elf),
        };
        let bootloader_screen = match files {
            Files::Built { .. } => None,
            Files::Release(_) => Some(bootloader_screen(bootloader)?),
        };
        let decoders = [
            Decoder::new("bootloader", "bootloader ", bootloader)?,
            Decoder::new("application", "", application)?,
        ];
        let addresses = [
            symbol(bootloader, "_SEGGER_RTT")?,
            symbol(application, "_SEGGER_RTT")?,
        ];
        let logs = [
            (addresses[0], LogBuffer::read_only(addresses[0])),
            (addresses[1], LogBuffer::new(addresses[1])),
        ];
        let mirror = symbol(application, "DISPLAY_MIRROR")?.into();
        let bootloader_entry = entry(bootloader)?;

        let mut images = Images::default();
        if let Files::Release(files) = &files {
            images.application = files.application.bin.clone();
        }
        let mut never_confirms_count = None;
        if let Some(elf) = &update_files.never_confirms {
            let failed = |e| format!("the application that never confirms its start: {e}");
            let (address, image) = flash_contents(elf).map_err(failed)?;
            if address != u64::from(ACTIVE) {
                return Err(failed(format!("it is for {address:#010x}")));
            }
            images.never_confirms = image;
            never_confirms_count = Some(symbol(elf, "NEVER_CONFIRMS").map_err(failed)?);
        }
        let previous_log = match &update_files.previous {
            Some(files) => Some(symbol(&files.application.elf, "_SEGGER_RTT")?),
            None => None,
        };
        let mut cleared = Vec::new();
        cleared.extend(previous_log.map(|address| (address, ID_WORDS)));
        cleared.extend(never_confirms_count.map(|address| (address, 1)));

        let mut probe = open_probe()?;
        probe.select_protocol(WireProtocol::Swd).map_err(text)?;
        probe.set_speed(SPEED_KHZ).map_err(text)?;
        let session = probe
            .attach(TargetSelector::from(CHIP), Permissions::default())
            .map_err(|e| format!("cannot connect to the coaster: {e}"))?;
        let mut swd = Swd {
            session,
            logs,
            mirror,
            bootloader_screen,
            reader: LogReader::default(),
            is_readable: [true; 2],
            cleared,
            bootloader_entry,
        };
        swd.flash(&files)
            .map_err(|e| format!("cannot flash the coaster: {e}"))?;

        let swd = Arc::new(Mutex::new(swd));
        let is_done = Arc::new(AtomicBool::new(false));
        let log_thread = thread::spawn({
            let (swd, is_done) = (swd.clone(), is_done.clone());
            move || {
                while !is_done.load(Ordering::Relaxed) {
                    lock(&swd).poll_log();
                    thread::sleep(LOG_PERIOD);
                }
            }
        });
        Ok(Self {
            swd,
            decoders,
            is_done,
            log_thread: Some(log_thread),
            commands: None,
            started: Instant::now(),
            earlier_log: Vec::new(),
            encoder: None,
            files,
            update_files,
            images,
            previous_log,
            never_confirms_count,
            tool: None,
            rolls_back: false,
        })
    }

    /// Gives the time at which the firmware could start to run, and these parts of flash. See [`Swd::start`].
    fn start_firmware(
        &mut self,
        is_button_pressed: bool,
        parts: &[(u32, usize)],
    ) -> Result<(Instant, Vec<Vec<u8>>), String> {
        self.commands = None;
        self.encoder = None;
        for decoder in &mut self.decoders {
            decoder.restart();
            decoder.has_logged = false;
        }
        let mut swd = lock(&self.swd);
        if std::mem::take(&mut self.rolls_back) {
            swd.is_readable[1] = true;
        }
        let started = swd.start(is_button_pressed, parts);
        drop(swd);
        // It has lost the coaster, and could take the port of the next start
        self.tool = None;
        started
    }

    /// The connection for test commands. The port goes away and comes back when the coaster starts.
    fn connect(&mut self) -> Result<&mut Commands, String> {
        let started = Instant::now();
        let mut problem = format!("no USB device called {USB_PRODUCT}");
        while self.commands.is_none() {
            if started.elapsed() > USB_LIMIT {
                return Err(problem);
            }
            match open_port() {
                Ok(Some(commands)) => self.commands = Some(commands),
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(e) => {
                    problem = e;
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
        Ok(self.commands.as_mut().expect("it was just opened"))
    }
}

fn lock(swd: &Mutex<Swd>) -> MutexGuard<'_, Swd> {
    // If a test panicked with it, the next start still puts everything right. The log thread cannot panic with it
    swd.lock().unwrap_or_else(|e| e.into_inner())
}

/// The probe in PROBE_RS_PROBE, or the only one there is.
fn open_probe() -> Result<Probe, String> {
    let lister = Lister::new();
    if let Ok(selector) = std::env::var("PROBE_RS_PROBE") {
        let selector: DebugProbeSelector = selector.parse().map_err(text)?;
        return lister.open(selector).map_err(text);
    }
    match lister.list_all().as_slice() {
        [] => Err("there is no debug probe".into()),
        [probe] => probe.open().map_err(text),
        probes => {
            let names: Vec<_> = probes.iter().map(text).collect();
            let names = names.join("\n  ");
            Err(format!(
                "choose a debug probe with PROBE_RS_PROBE:\n  {names}"
            ))
        }
    }
}

/// Opens the port of the test image, and makes sure that it answers. Gives nothing if there is none.
fn open_port() -> Result<Option<Commands>, String> {
    let ports = serialport::available_ports().map_err(text)?;
    let ports = ports.into_iter().filter_map(|port| match port.port_type {
        SerialPortType::UsbPort(usb) if is_test_image(&usb) => {
            Some((usb.interface, port.port_name))
        }
        _ => None,
    });
    // The port for test commands comes after those of other features
    let Some((_, name)) = ports.max() else {
        return Ok(None);
    };
    let mut commands = Commands::open(Path::new(&name)).map_err(|e| format!("{name}: {e}"))?;
    commands.time_limit = USB_LIMIT;
    match commands.send("version") {
        Ok(_) => Ok(Some(commands)),
        // It was the port from before the restart
        Err(Failure::Closed) => Ok(None),
        Err(failure) => Err(format!("{name}: {}", describe(failure))),
    }
}

fn is_test_image(usb: &UsbPortInfo) -> bool {
    (usb.vid, usb.pid) == USB_ID && usb.product.as_deref() == Some(USB_PRODUCT)
}

impl Device for RealCoaster {
    fn start(&mut self) -> Result<(), String> {
        self.earlier_log.clear();
        self.started = Instant::now();
        let erased = lock(&self.swd).erase_settings();
        erased.map_err(|e| format!("cannot erase the settings: {e}"))?;
        (self.started, _) = self.start_firmware(false, &[])?;
        Ok(())
    }

    fn start_with_button_pressed(&mut self) -> Result<(), String> {
        self.started = Instant::now();
        (self.started, _) = self.start_firmware(true, &[])?;
        Ok(())
    }

    fn press_button(&mut self) -> Result<(), String> {
        lock(&self.swd).write(BUTTON, BUTTON_PRESSED)
    }

    fn release_button(&mut self) -> Result<(), String> {
        lock(&self.swd).write(BUTTON, LET_GO)
    }

    fn expect_restart(&mut self) {
        lock(&self.swd).reader.expect_restart();
        // Its messages are from the start before
        let [bootloader, _] = &mut self.decoders;
        bootloader.restart();
        bootloader.has_logged = false;
    }

    fn turn(&mut self, clockwise: bool) -> Result<(), String> {
        let level = |is_high| if is_high { ENCODER_HIGH } else { ENCODER_LOW };
        let mut levels = match self.encoder {
            Some(levels) => levels,
            None => {
                // The knob can rest with its contacts open or closed
                let mut swd = lock(&self.swd);
                let pins = swd.read(GPIO_IN)?;
                let levels = ENCODER_BITS.map(|bit| pins >> bit & 1 == 1);
                for (register, is_high) in ENCODER.into_iter().zip(levels) {
                    swd.write(register, level(is_high))?;
                }
                levels
            }
        };
        for line in if clockwise { [0, 1] } else { [1, 0] } {
            levels[line] = !levels[line];
            lock(&self.swd).write(ENCODER[line], level(levels[line]))?;
            thread::sleep(ENCODER_PAUSE);
        }
        self.encoder = Some(levels);
        Ok(())
    }

    fn restart(&mut self) -> Result<(), String> {
        self.restart_and_read(&[]).map(drop)
    }

    fn time(&self) -> Duration {
        self.started.elapsed()
    }

    fn pause(&mut self, time: Duration) -> Result<(), String> {
        thread::sleep(time);
        Ok(())
    }

    fn send(&mut self, command: &str) -> Result<Vec<String>, String> {
        let commands = self.connect()?;
        (commands.time_limit, commands.send_again) = if command.starts_with("log ") {
            (LOG_LIMIT, LOG_LIMIT)
        } else {
            (USB_LIMIT, SEND_AGAIN)
        };
        commands.send(command).map_err(describe)
    }

    fn screen(&mut self) -> Result<Option<Screen>, String> {
        lock(&self.swd).screen()
    }

    fn log(&mut self) -> Vec<LogLine> {
        let found = lock(&self.swd).reader.take();
        let mut lines = std::mem::take(&mut self.earlier_log);
        for found in found {
            match found {
                Found::Log(image, event) => self.decoders[image].read(event, &mut lines),
                Found::Fault(line) => lines.push(LogLine::fault(line)),
            }
        }
        lines
    }

    fn has_logged(&self, image: Image) -> bool {
        let [bootloader, application] = &self.decoders;
        match image {
            Image::Bootloader => bootloader.has_logged,
            Image::Application => application.has_logged,
        }
    }

    fn bootloader_screen_memory(&mut self) -> Result<Vec<u8>, String> {
        lock(&self.swd).bootloader_screen_memory()
    }

    fn usb_ports(&mut self) -> Result<Vec<UsbPort>, String> {
        let ports = serialport::available_ports().map_err(text)?;
        let ports = ports.into_iter().filter_map(|port| match port.port_type {
            SerialPortType::UsbPort(usb) => Some(UsbPort {
                id: (usb.vid, usb.pid),
                manufacturer: usb.manufacturer,
                product: usb.product,
                name: port.port_name,
            }),
            _ => None,
        });
        Ok(ports.collect())
    }

    fn open_usb_port(&mut self, name: &str) -> Result<(), String> {
        // USB has no baud rate, but the library asks for one
        let port = serialport::new(name, 115_200).open();
        port.map(drop).map_err(text)
    }

    fn release(&self) -> Option<&Release> {
        match &self.files {
            Files::Built { .. } => None,
            Files::Release(files) => Some(&files.release),
        }
    }

    fn updates(&mut self) -> Result<&mut dyn Updates, String> {
        Ok(self)
    }
}

impl Updates for RealCoaster {
    fn install(&mut self, what: Installed, data: Option<(u32, Vec<u8>)>) -> Result<(), String> {
        let Files::Release(release) = &self.files else {
            return Err("only the files of a release can be replaced".into());
        };
        let previous = self.update_files.previous.as_ref();
        let previous = previous.ok_or("the files of the release before are missing")?;
        let bootloader = match what {
            Installed::PreviousRelease => &previous.bootloader,
            Installed::PreviousApplication => &release.bootloader,
        };

        let mut swd = lock(&self.swd);
        swd.halt()?;
        swd.program(&both(bootloader, &previous.application))?;
        swd.erase_stored()?;
        if let Some((address, bytes)) = data {
            swd.program(&[(address.into(), &bytes)])?;
        }
        swd.is_readable = [what == Installed::PreviousApplication, false];
        swd.bootloader_entry = entry(&bootloader.elf)?;
        Ok(())
    }

    fn recover(&mut self) -> Result<(), String> {
        self.tool = None;
        self.rolls_back = false;
        let bootloader = match &self.files {
            Files::Built { bootloader, .. } => bootloader,
            Files::Release(files) => &files.bootloader.elf,
        };
        let mut swd = lock(&self.swd);
        swd.halt()?;
        swd.flash(&self.files)?;
        swd.is_readable = [true; 2];
        swd.bootloader_entry = entry(bootloader)?;
        Ok(())
    }

    fn images(&self) -> &Images {
        &self.images
    }

    fn restart_and_read(&mut self, parts: &[(u32, usize)]) -> Result<Vec<Vec<u8>>, String> {
        lock(&self.swd).poll_log();
        self.earlier_log = self.log();
        let (_, read) = self.start_firmware(false, parts)?;
        Ok(read)
    }

    fn previous_application_runs(&mut self) -> Result<bool, String> {
        let address = self
            .previous_log
            .ok_or("the place of its log is not known")?;
        let mut swd = lock(&self.swd);
        let mut core = swd.session.core(0).map_err(text)?;
        has_written_log(&mut CoreMemory(&mut core), address)
    }

    fn never_confirms_count(&mut self) -> Result<Option<u32>, String> {
        let address = self.never_confirms_count;
        let address = address.ok_or("the place of its count is not known")?;
        let mut words = [0; 2];
        let mut swd = lock(&self.swd);
        let mut core = swd.session.core(0).map_err(text)?;
        core.read_32(address.into(), &mut words).map_err(text)?;
        let [mark, count] = words;
        Ok((mark == NEVER_CONFIRMS_MARK).then_some(count))
    }

    fn start_tool(&mut self, port: &str, image: &[u8], announced: Announced) -> Result<(), String> {
        let loader = self.update_files.loader.as_ref();
        let loader = loader.ok_or("the command-line tool is missing")?;
        // The one before must let go of the port
        self.tool = None;
        lock(&self.swd).empty_bootloader_log(true);
        self.tool = Some(Tool::start(loader, port, image, announced)?);
        if announced == Announced::Right {
            // The application that runs next is the one in this image
            let is_release = image.starts_with(&self.images.application);
            lock(&self.swd).is_readable[1] = is_release;
            self.rolls_back = !is_release;
        }
        Ok(())
    }

    fn tool_result(&mut self) -> Result<Option<ToolResult>, String> {
        let tool = self.tool.as_mut();
        let result = tool.ok_or("the tool was not started")?.result();
        if !matches!(result, Ok(None)) {
            lock(&self.swd).empty_bootloader_log(false);
        }
        result
    }

    fn stop_tool(&mut self) {
        self.tool = None;
        lock(&self.swd).empty_bootloader_log(false);
    }
}

impl Drop for RealCoaster {
    fn drop(&mut self) {
        self.is_done.store(true, Ordering::Relaxed);
        if let Some(thread) = self.log_thread.take() {
            let _ = thread.join();
        }
        if let Err(e) = lock(&self.swd).let_go() {
            eprintln!("The coaster was not restarted at the end: {e}");
        }
    }
}
