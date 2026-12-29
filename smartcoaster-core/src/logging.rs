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

//! One set of log macros for both targets: `defmt` on the coaster, the `log` crate on a computer.
//!
//! On a computer each argument is wrapped, because `defmt` prints with `{}` some types that have no `Display`.

#[cfg(target_os = "none")]
#[allow(unused_imports, reason = "not every level is in use at any one time")]
pub(crate) use defmt::{Debug2Format, debug, error, info, trace, warn};

#[cfg(not(target_os = "none"))]
pub(crate) use computer::*;

#[cfg(not(target_os = "none"))]
mod computer {
    use core::fmt::{Debug, Display, Formatter, LowerHex, Result};

    /// Stands in for `defmt::Debug2Format`.
    pub(crate) struct Debug2Format<'a, T: ?Sized>(pub &'a T);

    impl<T: Debug + ?Sized> Debug for Debug2Format<'_, T> {
        fn fmt(&self, f: &mut Formatter<'_>) -> Result {
            self.0.fmt(f)
        }
    }

    /// Lets a log message print any `Debug` type with `{}`.
    pub(crate) struct Argument<'a, T: ?Sized>(pub &'a T);

    impl<T: Debug + ?Sized> Debug for Argument<'_, T> {
        fn fmt(&self, f: &mut Formatter<'_>) -> Result {
            self.0.fmt(f)
        }
    }

    impl<T: Debug + ?Sized> Display for Argument<'_, T> {
        fn fmt(&self, f: &mut Formatter<'_>) -> Result {
            self.0.fmt(f)
        }
    }

    impl<T: LowerHex + ?Sized> LowerHex for Argument<'_, T> {
        fn fmt(&self, f: &mut Formatter<'_>) -> Result {
            self.0.fmt(f)
        }
    }

    macro_rules! log_at {
        ($level:ident, $format:literal $(, $argument:expr)* $(,)?) => {
            ::log::log!(::log::Level::$level, $format $(, $crate::logging::Argument(&$argument))*)
        };
    }

    macro_rules! trace { ($($t:tt)*) => { $crate::logging::log_at!(Trace, $($t)*) }; }
    macro_rules! debug { ($($t:tt)*) => { $crate::logging::log_at!(Debug, $($t)*) }; }
    #[allow(unused_macros, reason = "not every level is in use at any one time")]
    macro_rules! info { ($($t:tt)*) => { $crate::logging::log_at!(Info, $($t)*) }; }
    macro_rules! warning { ($($t:tt)*) => { $crate::logging::log_at!(Warn, $($t)*) }; }
    macro_rules! error { ($($t:tt)*) => { $crate::logging::log_at!(Error, $($t)*) }; }

    #[allow(unused_imports, reason = "not every level is in use at any one time")]
    pub(crate) use {debug, error, info, log_at, trace, warning as warn};
}

#[cfg(test)]
mod tests {
    extern crate std;

    use crate::logging::{Debug2Format, debug, error, info, trace, warn};
    use std::string::{String, ToString};
    use std::sync::Mutex;
    use std::vec::Vec;

    static RECORDS: Mutex<Vec<(log::Level, String)>> = Mutex::new(Vec::new());

    struct Recorder;

    impl log::Log for Recorder {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            let entry = (record.level(), record.args().to_string());
            RECORDS.lock().unwrap().push(entry);
        }

        fn flush(&self) {}
    }

    // The only test in this program, because the logger is shared by the whole process
    #[test]
    fn messages_reach_the_log_crate() {
        #[derive(Debug)]
        #[expect(dead_code, reason = "read only through Debug")]
        struct NoDisplay(u8);

        log::set_logger(&Recorder).unwrap();
        log::set_max_level(log::LevelFilter::Trace);

        trace!("no arguments");
        debug!("range 0x{:x} to 0x{:x}", 255u32, 4096u32);
        info!("{} of {:?}", 3, Some(2.5f32));
        warn!("bytes {}", &[1u8, 2][..]);
        error!(
            "failed: {}, {:?}",
            Debug2Format(&NoDisplay(7)),
            NoDisplay(8),
        );

        let expected = [
            (log::Level::Trace, "no arguments"),
            (log::Level::Debug, "range 0xff to 0x1000"),
            (log::Level::Info, "3 of Some(2.5)"),
            (log::Level::Warn, "bytes [1, 2]"),
            (log::Level::Error, "failed: NoDisplay(7), NoDisplay(8)"),
        ];
        let expected = expected.map(|(level, text)| (level, text.to_string()));
        assert_eq!(*RECORDS.lock().unwrap(), expected);
    }
}
