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

//! Bugs that show on a screen. Each test checks the correct behaviour. While the bug is open, the test is marked as an
//! expected failure with the number of its issue. When it is fixed, remove the mark, and run `cargo xtask update-golden`.

mod common;

use common::golden::pixels;
use common::screens::{BUILD_INFO, NoPanel, Screens, with_screens};
use common::{MemorySettings, run};
use core::convert::Infallible;
use embassy_sync::pubsub::PubSubChannel;
use embassy_time::{Duration, MockDriver};
use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::geometry::{OriginDimensions, Point, Size};
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_8X13};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};
use embedded_graphics::{Drawable, Pixel};
use sh1106::mode::GraphicsMode;
use smartcoaster_core::application::application_state::{
    ApplicationState, CalibrationStateSubstates, ConfirmationId,
};
use smartcoaster_core::application::messaging::ApplicationData;
use smartcoaster_core::drink_monitor::messaging::{
    DrinkMonitoringUpdate, MonitoringStateSubstates,
};
use smartcoaster_core::hmi::display_recorder::{DisplayMirror, HEIGHT, Recorder, WIDTH};
use smartcoaster_core::hmi::messaging::UiActionChannel;
use smartcoaster_core::hmi::screens::monitoring::MonitoringScreen;
use smartcoaster_core::hmi::screens::settings_menu::display_options::DisplayTimeoutOptions;
use smartcoaster_core::hmi::screens::settings_screens::heap_status::HeapStatusScreen;
use smartcoaster_core::hmi::screens::{UiDrawer, UiInput, UiInputHandler};
use smartcoaster_core::storage::settings::{SettingValue, SettingsAccessorId};
use smartcoaster_shared_utils::bootloader_screens::{
    BootloaderStatusMessage, draw_bootloader_screen,
};
use smartcoaster_shared_utils::screen_text::draw_message_screen_no_reformat;
use smartcoaster_test_macros::req;
use std::ops::Range;

/// The pixels of what `draw` draws.
fn drawn(draw: impl FnOnce(&mut GraphicsMode<Recorder<NoPanel>>)) -> Vec<u8> {
    let mirror: &'static DisplayMirror = Box::leak(Box::new(DisplayMirror::new()));
    let mut display = Recorder::graphics_mode(NoPanel, mirror);
    draw(&mut display);
    display.flush().unwrap();
    pixels(&mirror.read().unwrap())
}

fn rows(pixels: &[u8], rows: Range<usize>) -> &[u8] {
    &pixels[rows.start * WIDTH..rows.end * WIDTH]
}

/// Whether some rows show only this text, centred. The middle of the display is between two columns, so a text may be
/// centred on either.
fn is_centred(
    actual: &[u8],
    shown: Range<usize>,
    text: &str,
    top: i32,
    font: &MonoFont<'_>,
) -> bool {
    let middle = WIDTH as i32 / 2;
    [middle - 1, middle].into_iter().any(|x| {
        let style = TextStyleBuilder::new()
            .alignment(Alignment::Center)
            .baseline(Baseline::Top)
            .build();
        let expected = drawn(|display| {
            let font = MonoTextStyle::new(font, BinaryColor::On);
            Text::with_text_style(text, Point::new(x, top), font, style)
                .draw(display)
                .unwrap();
        });
        rows(actual, shown.clone()) == rows(&expected, shown.clone())
    })
}

/// Counts what is drawn outside the display, and so is not seen.
#[derive(Default)]
struct Outside(usize);

impl OriginDimensions for Outside {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Outside {
    type Color = BinaryColor;
    type Error = Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Infallible> {
        let is_outside = |point: Point| {
            !(0..WIDTH as i32).contains(&point.x) || !(0..HEIGHT as i32).contains(&point.y)
        };
        self.0 += pixels
            .into_iter()
            .filter(|Pixel(point, colour)| colour.is_on() && is_outside(*point))
            .count();
        Ok(())
    }
}

/// Gives a screen some data, and returns the number of lit pixels it then draws outside the display.
fn pixels_outside(mut screen: impl UiInputHandler + UiDrawer, data: Vec<ApplicationData>) -> usize {
    let requests: &'static UiActionChannel = Box::leak(Box::new(PubSubChannel::new()));
    let publisher = requests.publisher().unwrap();
    for data in data {
        run(screen.ui_input_handler(UiInput::ApplicationData(data), &publisher));
    }
    let mut outside = Outside::default();
    screen.draw(&mut outside).unwrap();
    outside.0
}

#[test]
#[req("SET-07")]
fn the_display_stays_on_for_the_timeout_in_the_menu() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        screens.state(ApplicationState::Settings).await;
        // The menu shows this timeout when none is stored. See golden/menu/device-display-timeout-30.png
        let in_menu = u64::from(DisplayTimeoutOptions::DEFAULT);
        MockDriver::get().advance(Duration::from_secs((in_menu - 1) * 60));
        let is_blank = pixels(&screens.frame().await).iter().all(|p| *p == 0);
        assert!(
            !is_blank,
            "the display is off before the {in_menu} minutes in the menu"
        );
    });
}

#[test]
#[req("SYS-03")]
fn heap_status_fits_the_display() {
    for (used, free) in [(1532, 14852), (14852, 1532)] {
        let data = vec![ApplicationData::HeapStatus { used, free }];
        let outside = pixels_outside(HeapStatusScreen::new(), data);
        assert_eq!(
            outside, 0,
            "pixels outside the display with {used} used and {free} free"
        );
    }
}

fn centred_message(lines: &str) -> Vec<u8> {
    drawn(|display| {
        draw_message_screen_no_reformat(display, lines, Alignment::Center).unwrap();
    })
}

#[test]
#[req("WGH-02")]
fn application_messages_are_centred() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        let start_up = pixels(&screens.frame().await);
        screens.state(ApplicationState::Calibration).await;
        let step = CalibrationStateSubstates::Tare;
        screens
            .data(ApplicationData::CalibrationSubstate(step))
            .await;
        let calibration = pixels(&screens.frame().await);
        let is_centred = start_up == centred_message("Starting up...")
            && calibration == centred_message("Remove items from\ndevice and press\nbutton");
        assert!(is_centred, "a message is not centred");
    });
}

#[test]
#[req("SET-10")]
fn the_confirmation_question_is_centred() {
    const TOP: i32 = 7;
    const ABOVE_BUTTONS: Range<usize> = 0..50;
    let question = "Are you sure you\nwish to clear the\nhistorical\nconsumption data?";
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        let clear = ConfirmationId::ClearHistoricalConsumptionLog;
        screens
            .state(ApplicationState::ConfirmationScreen(clear))
            .await;
        let actual = pixels(&screens.frame().await);
        assert!(
            is_centred(&actual, ABOVE_BUTTONS, question, TOP, &FONT_6X10),
            "the question is not centred"
        );
    });
}

#[test]
#[req("BOOT-02")]
fn bootloader_messages_are_centred() {
    let actual = drawn(|display| {
        draw_bootloader_screen(display, &BootloaderStatusMessage::HoldButton).unwrap();
    });
    let expected = centred_message("Continue to hold\nbutton to enter\nupdate mode.");
    assert!(actual == expected, "the message is not centred");
}

/// Opens Device & System. The first item, LED Brightness, is highlighted.
async fn open_device_and_system(screens: &Screens) {
    screens.state(ApplicationState::Settings).await;
    screens.input("+.").await;
}

async fn assert_press_changes_the_option(screens: &Screens) {
    let before = pixels(&screens.frame().await);
    screens.input(".").await;
    let after = pixels(&screens.frame().await);
    assert!(
        before != after,
        "issue #37: a press on the highlighted item did nothing"
    );
}

#[test]
#[req("SET-04")]
fn the_first_item_of_a_menu_page_can_be_pressed() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        open_device_and_system(&screens).await;
        assert_press_changes_the_option(&screens).await;
    });
}

#[test]
#[req("SET-04")]
fn an_item_can_be_pressed_after_turning_back() {
    with_screens(&MemorySettings::default(), BUILD_INFO, async |screens| {
        open_device_and_system(&screens).await;
        // On to the item after the next heading, and back over the heading
        screens.input("+-").await;
        assert_press_changes_the_option(&screens).await;
    });
}

#[test]
#[req("DSP-03")]
fn the_largest_total_fits_monitoring_layout_1() {
    // The first is shown as 10000
    for total in [9999.6, 10000.0, 99999.0] {
        let settings = &MemorySettings::default();
        let screen = run(MonitoringScreen::new(&settings));
        let placed = MonitoringStateSubstates::VesselPlaced;
        let data = [
            DrinkMonitoringUpdate::UpdateMonitoringSubstate(placed),
            DrinkMonitoringUpdate::TotalConsumed(total),
        ];
        let outside = pixels_outside(screen, data.map(ApplicationData::MonitoringUpdate).to_vec());
        assert_eq!(outside, 0, "pixels outside the display at {total} ml");
    }
}

#[test]
#[req("TGT-02")]
fn the_targets_are_centred() {
    const TOP: usize = 26;
    let daily = SettingsAccessorId::MonitoringTargetDaily;
    let hourly = SettingsAccessorId::MonitoringTargetHourly;
    for (target_type, to_save, text) in [(0, "+++++", "02000 ml/day"), (1, "++++", "0250 ml/hour")]
    {
        let settings = MemorySettings::with(&[
            (
                SettingsAccessorId::MonitoringTargetType,
                SettingValue::SmallUInt(target_type),
            ),
            (daily, SettingValue::UInt(2000)),
            (hourly, SettingValue::UInt(250)),
        ]);
        with_screens(&settings, BUILD_INFO, async |screens| {
            screens.state(ApplicationState::NumberEntry(daily)).await;
            // The target type chooses the target that opens. On to Save, so that no digit is underlined
            screens.input(to_save).await;
            let actual = pixels(&screens.frame().await);
            assert!(
                is_centred(&actual, TOP..TOP + 13, text, TOP as i32, &FONT_8X13),
                "{text} is not centred"
            );
        });
    }
}
