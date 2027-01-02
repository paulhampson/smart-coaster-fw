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

//! The test of the menu, and how other tests go through the menu and its entry screens.

use crate::coaster::Coaster;
use crate::reference::{Reference, reference};
use crate::suite::{WAITING, wait_until_scale_is_ready, wait_until_started};
use std::time::Duration;

/// Images of the menu, each with the item or option in its name highlighted.
macro_rules! menu {
    ($($name:literal),* $(,)?) => {
        [$(reference!("menu", $name)),*]
    };
}
pub(crate) use menu;

/// As in a coaster with default settings.
const SETTINGS: [Reference; 4] = menu![
    "settings-drink-monitoring",
    "settings-device-and-system",
    "settings-about",
    "settings-exit",
];
const DRINK_MONITORING: [Reference; 5] = menu![
    "drink-target-type-daily",
    "drink-target",
    "drink-daily-target-time",
    "drink-clear-logged-data",
    "drink-back",
];
const DEVICE_AND_SYSTEM: [Reference; 12] = menu![
    "device-led-brightness-medium",
    "device-brightness-medium",
    "device-display-timeout-30",
    "device-set-date-time",
    "device-calibration",
    "device-empty-limit",
    "device-test-mode",
    "device-heap-status",
    "device-error-log",
    "device-clear-error-log",
    "device-update-mode",
    "device-back",
];

/// Opens the menu from the monitoring screen.
pub fn open_menu(coaster: &mut Coaster) -> Result<(), String> {
    // After a start, a press only counts once the coaster has seen that the button is not held
    coaster.pause(Duration::from_millis(100))?;
    coaster.step("btn click", &SETTINGS[0])
}

/// Opens the menu from the monitoring screen, and its second page. This needs the default LED brightness.
pub fn open_system_menu(coaster: &mut Coaster) -> Result<(), String> {
    open_menu(coaster)?;
    coaster.step("enc 1", &SETTINGS[1])?;
    coaster.step("btn click", &DEVICE_AND_SYSTEM[0])
}

/// From the first item of a page, turns to the last one and on to the first, and then all the way back.
fn go_round(coaster: &mut Coaster, page: &[Reference]) -> Result<(), String> {
    for item in page[1..].iter().chain(&page[..1]) {
        coaster.step("enc 1", item)?;
    }
    for item in page.iter().rev() {
        coaster.step("enc -1", item)?;
    }
    Ok(())
}

/// HT-09
pub fn every_item(coaster: &mut Coaster) -> Result<(), String> {
    wait_until_started(coaster)?;
    wait_until_scale_is_ready(coaster)?;
    open_menu(coaster)?;
    go_round(coaster, &SETTINGS)?;

    for (index, page) in [&DRINK_MONITORING[..], &DEVICE_AND_SYSTEM]
        .into_iter()
        .enumerate()
    {
        if index > 0 {
            coaster.step("enc 1", &SETTINGS[index])?;
        }
        coaster.step("btn click", &page[0])?;
        go_round(coaster, page)?;
        coaster.step("enc -1", &page[page.len() - 1])?;
        coaster.step("btn click", &SETTINGS[index])?;
    }

    coaster.step("enc 1", &SETTINGS[2])?;
    coaster.step("enc 1", &SETTINGS[3])?;
    coaster.step("btn click", &WAITING)?;
    // At the first item, not at the one that was highlighted last
    open_menu(coaster)?;
    coaster.note_matches();
    Ok(())
}

/// The images of a screen where the user enters a number or a time.
pub struct EntryScreen {
    /// Each field while it is highlighted, and while it is edited
    pub fields: &'static [[Reference; 2]],
    pub save: &'static Reference,
    pub cancel: &'static Reference,
    /// The menu item that opens it
    pub item: &'static Reference,
}

macro_rules! entry_screen {
    ($screen:literal, [$($field:literal),*], $item:literal) => {
        $crate::menu::EntryScreen {
            fields: &[$([
                $crate::reference::reference!("settings", concat!($screen, "-", $field)),
                $crate::reference::reference!("settings", concat!($screen, "-", $field, "-editing")),
            ]),*],
            save: &$crate::reference::reference!("settings", concat!($screen, "-save")),
            cancel: &$crate::reference::reference!("settings", concat!($screen, "-cancel")),
            item: &$crate::reference::reference!("menu", $item),
        }
    };
}
pub(crate) use entry_screen;

impl EntryScreen {
    /// Opens it from its menu item, looks at every field, changes the first one, and cancels. Needs the value that the images have.
    pub fn look_and_cancel(&self, coaster: &mut Coaster) -> Result<(), String> {
        coaster.step("btn click", &self.fields[0][0])?;
        for (index, [highlighted, editing]) in self.fields.iter().enumerate() {
            coaster.step("btn click", editing)?;
            coaster.step("btn click", highlighted)?;
            let next = self.fields.get(index + 1);
            coaster.step("enc 1", next.map_or(self.save, |[next, _]| next))?;
        }
        coaster.step("enc 1", self.cancel)?;
        // Cancel can only be seen to work after a change
        coaster.step("enc 1", &self.fields[0][0])?;
        coaster.step("btn click", &self.fields[0][1])?;
        for command in ["enc 1", "btn click", "enc -1"] {
            coaster.send(command)?;
        }
        coaster.step("btn click", self.item)
    }

    /// Opens it from its menu item, turns each field by this many steps, and saves. Needs the value that the images have.
    pub fn enter(&self, coaster: &mut Coaster, steps: &[i32]) -> Result<(), String> {
        assert_eq!(steps.len(), self.fields.len(), "a field is missing");
        coaster.step("btn click", &self.fields[0][0])?;
        for steps in steps {
            if *steps != 0 {
                coaster.send("btn click")?;
                coaster.send(&format!("enc {steps}"))?;
                coaster.send("btn click")?;
            }
            coaster.send("enc 1")?;
        }
        // On Save
        coaster.step("btn click", self.item)
    }
}
