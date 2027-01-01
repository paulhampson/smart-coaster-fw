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

//! The evidence files hold what happened, and no earlier file is lost.

mod common;

use common::{BLANK, Pretend, new_folder};
use smartcoaster_on_target::device::{Kind, LogLine};
use smartcoaster_on_target::evidence::Evidence;
use smartcoaster_on_target::runner::{Test, Tests, run};
use std::fs;
use std::time::Duration;

#[test]
fn log_commands_screens_and_results_are_kept() {
    let folder = new_folder("kept");
    let evidence = Evidence::create(&folder).unwrap();
    let test = Test {
        id: "T-01",
        name: "Sends <things>",
        requirements: &[],
        needs: Tests::TestImage,
        limit: Duration::from_secs(5),
        expected_errors: &[],
        run: |coaster| {
            coaster.send("status")?;
            coaster.note("noise < 1 g".into());
            coaster.save_screen("blank")?;
            coaster.send("dance").map(|_| ())
        },
    };
    let line = LogLine {
        kind: Kind::Error,
        text: "Failed & \"stopped\"".into(),
    };
    let mut device = Pretend {
        log: vec![(Duration::ZERO, line)],
        screens: vec![(Duration::ZERO, BLANK.into())],
        ..Default::default()
    };
    let outcomes = run(&[test], &mut device, &evidence, &mut |_| {});
    evidence
        .finish(&outcomes, &[("power", "reset by the probe".into())])
        .unwrap();

    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    assert_eq!(read("T-01/log.txt"), "ERROR Failed & \"stopped\"\n");
    assert_eq!(
        read("T-01/commands.txt"),
        "0.000 > status\n0.000 < state=Monitoring substate=WaitingForActivity layout=1\n\
         0.000 > dance\n0.000 < refused: unknown-command\n"
    );
    let png = fs::read(folder.join("T-01/blank.png")).unwrap();
    assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n");

    let results = read("junit.xml");
    for part in [
        "tests=\"1\" failures=\"1\"",
        "<property name=\"power\" value=\"reset by the probe\"/>",
        "name=\"T-01 Sends &lt;things&gt;\"",
        "`dance`: refused: unknown-command",
        "<system-out>noise &lt; 1 g</system-out>",
        "error in the log: Failed &amp; &quot;stopped&quot;",
    ] {
        assert!(results.contains(part), "no {part} in\n{results}");
    }
}

#[test]
fn a_folder_with_files_in_it_is_refused_and_left_alone() {
    let folder = new_folder("refused");
    fs::create_dir_all(&folder).unwrap();
    assert!(Evidence::create(&folder).is_ok(), "an empty folder is fine");
    fs::write(folder.join("mine"), "important").unwrap();
    let refusal = Evidence::create(&folder).err().unwrap();
    assert!(refusal.contains("has files in it"), "{refusal}");
    assert_eq!(
        fs::read_to_string(folder.join("mine")).unwrap(),
        "important"
    );
}
