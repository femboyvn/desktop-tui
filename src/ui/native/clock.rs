use crate::config::preferences::PanelPreferences;
use crate::config::time_tools::{ClockFace, TimeChoices, TimeTools};
use appcui::prelude::*;
use chrono::{NaiveDateTime, NaiveTime, Timelike};
use std::f64::consts::TAU;
use std::rc::Rc;

mod digital;
mod pride;

const FACES: [(ClockFace, &str); 9] = [
    (ClockFace::Classic, "Classic analog"),
    (ClockFace::Minimal, "Minimal analog"),
    (ClockFace::Plain, "Plain digital"),
    (ClockFace::SevenSegment, "Seven-segment digital"),
    (ClockFace::Roman, "Roman analog"),
    (ClockFace::Flip, "Flip clock"),
    (ClockFace::Binary, "Binary clock"),
    (ClockFace::Words, "Word clock"),
    (ClockFace::Pride, "Pride digital (large)"),
];

struct Reading {
    time: NaiveTime,
    format: &'static str,
    seconds: bool,
}
impl Reading {
    fn new(now: NaiveDateTime, panel: &PanelPreferences) -> Self {
        Self { time: now.time(), format: panel.time_format(), seconds: panel.show_seconds }
    }
    fn update(&mut self, now: NaiveDateTime, panel: &PanelPreferences) -> bool {
        let next = Self::new(now, panel);
        let changed = self.format != next.format || self.time.hour() != next.time.hour() ||
            self.time.minute() != next.time.minute() || (next.seconds && self.time.second() != next.time.second());
        *self = next;
        changed
    }
    fn paint(&self, surface: &mut Surface, size: Size, theme: &Theme, face: ClockFace) {
        surface.clear(Character::with_attributes(' ', theme.window.normal));
        if size.width == 0 || size.height == 0 { return; }
        if matches!(face, ClockFace::Classic | ClockFace::Minimal | ClockFace::Roman) && let Some(dial) = Dial::fit(size) {
            dial.paint(surface, theme, self, face);
            return;
        }
        let text = self.time.format(self.format).to_string();
        let (time, suffix) = text.split_once(' ').unwrap_or((&text, ""));
        let hour = if suffix.is_empty() { self.time.hour() } else { self.time.hour12().1 };
        let parts = [hour, self.time.minute(), self.time.second()];
        let values = if self.seconds { &parts[..] } else { &parts[..2] };
        let painted = match face {
            ClockFace::SevenSegment => paint_segments(surface, size, theme, time, suffix),
            ClockFace::Flip => digital::flip(surface, size, theme, values, suffix),
            ClockFace::Binary => digital::binary(surface, size, theme, values, suffix),
            ClockFace::Words => digital::words(surface, size, theme, values, suffix),
            ClockFace::Pride => pride::paint(surface, size, time, suffix),
            _ => false,
        };
        if painted { return; }
        let x = size.width.saturating_sub(text.len() as u32) / 2;
        surface.write_string(x as i32, (size.height / 2) as i32, &text, theme.text.enphasized_1, false);
    }
}

struct Dial { center: Point, radius: i32 }
impl Dial {
    fn fit(size: Size) -> Option<Self> {
        // Terminal cells are typically twice as tall as they are wide. Leave
        // space at the circumference for the hour labels.
        let radius = (size.width.saturating_sub(3) / 4).min(size.height.saturating_sub(1) / 2);
        (radius >= 4).then(|| Self {
            center: Point::new((size.width / 2) as i32, (size.height / 2) as i32),
            radius: radius as i32,
        })
    }
    fn point(&self, turn: f64, length: i32) -> Point {
        let (sin, cos) = (turn * TAU).sin_cos();
        Point::new(self.center.x + (sin * f64::from(length * 2)).round() as i32,
            self.center.y - (cos * f64::from(length)).round() as i32)
    }
    fn paint_marks(&self, surface: &mut Surface, theme: &Theme, face: ClockFace) {
        const ROMAN: [&str; 12] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"];
        const CLASSIC: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"];
        let labels = if face == ClockFace::Roman { ROMAN } else { CLASSIC };
        for hour in 1..=12 {
            let mark = self.point(f64::from(hour) / 12.0, self.radius);
            if face == ClockFace::Minimal {
                let tick = if hour % 3 == 0 { '▪' } else { '·' };
                surface.write_char(mark.x, mark.y, Character::with_attributes(tick, theme.lines.normal));
            } else {
                let label = labels[hour as usize - 1];
                let mut attr = theme.text.normal;
                if face == ClockFace::Roman && hour % 3 == 0 { attr.flags |= CharFlags::Bold; }
                surface.write_string(mark.x - label.len() as i32 / 2, mark.y, label, attr, false);
            }
        }
    }
    fn paint(&self, surface: &mut Surface, theme: &Theme, reading: &Reading, face: ClockFace) {
        // Shorter hands are drawn last, so hands sharing an angle remain identifiable.
        let second = if reading.seconds { reading.time.second() } else { 0 };
        let minute = f64::from(reading.time.minute()) + f64::from(second) / 60.0;
        let hour = f64::from(reading.time.hour() % 12) + minute / 60.0;
        let minute_length = ((f64::from(self.radius) * 0.72).round() as i32).min(self.radius - 2);
        let hour_length = ((f64::from(minute_length) * 0.6).round() as i32).min(minute_length - 1);
        let Point { x, y } = self.center;
        if reading.seconds {
            let end = self.point(f64::from(second) / 60.0, self.radius - 1);
            surface.fill_line(x, y, end.x, end.y, Character::with_attributes('·', theme.text.warning));
        }
        let end = self.point(minute / 60.0, minute_length);
        surface.draw_line(x, y, end.x, end.y, LineType::Ascii, theme.text.enphasized_2);
        let end = self.point(hour / 12.0, hour_length);
        surface.fill_line(x, y, end.x, end.y, Character::with_attributes('█', theme.text.enphasized_1));
        surface.write_char(x, y, Character::with_attributes('●', theme.text.normal));
        // Rounding the hand endpoint can put it on the edge of a wide numeral.
        self.paint_marks(surface, theme, face);
    }
}

const DIGITS: [[&str; 5]; 10] = [
    ["┏━┓", "┃ ┃", "┃ ┃", "┃ ┃", "┗━┛"],
    ["  ╻", "  ┃", "  ┃", "  ┃", "  ╹"],
    ["╺━┓", "  ┃", "┏━┛", "┃  ", "┗━╸"],
    ["╺━┓", "  ┃", "╺━┫", "  ┃", "╺━┛"],
    ["╻ ╻", "┃ ┃", "┗━┫", "  ┃", "  ╹"],
    ["┏━╸", "┃  ", "┗━┓", "  ┃", "╺━┛"],
    ["┏━╸", "┃  ", "┣━┓", "┃ ┃", "┗━┛"],
    ["╺━┓", "  ┃", "  ┃", "  ┃", "  ╹"],
    ["┏━┓", "┃ ┃", "┣━┫", "┃ ┃", "┗━┛"],
    ["┏━┓", "┃ ┃", "┗━┫", "  ┃", "╺━┛"],
];

fn paint_segments(surface: &mut Surface, size: Size, theme: &Theme, time: &str, suffix: &str) -> bool {
    // A digit is three cells wide, a colon one, with a space between glyphs.
    let width = time.bytes().map(|byte| if byte == b':' { 2 } else { 4 }).sum::<u32>() - 1;
    let width = width + if suffix.is_empty() { 0 } else { 1 + suffix.len() as u32 };
    if size.width < width || size.height < 5 { return false; }
    let mut x = ((size.width - width) / 2) as i32;
    let y = ((size.height - 5) / 2) as i32;
    for byte in time.bytes() {
        if byte == b':' {
            for row in [1, 3] {
                surface.write_char(x, y + row, Character::with_attributes('•', theme.text.enphasized_1));
            }
            x += 2;
        } else {
            for (row, line) in DIGITS[usize::from(byte - b'0')].iter().enumerate() {
                surface.write_string(x, y + row as i32, line, theme.text.enphasized_1, false);
            }
            x += 4;
        }
    }
    surface.write_string(x, y + 4, suffix, theme.text.normal, false);
    true
}

#[CustomControl(overwrite = OnPaint)]
struct ClockDisplay { reading: Reading, choices: Rc<TimeChoices> }
impl OnPaint for ClockDisplay {
    fn on_paint(&self, surface: &mut Surface, theme: &Theme) {
        self.reading.paint(surface, self.size(), theme, self.choices.get().face);
    }
}

#[Window(events = WindowEvents+ComboBoxEvents)]
pub(crate) struct ClockWindow {
    selector: Handle<ComboBox>,
    display: Handle<ClockDisplay>,
    closing: bool,
}
impl ClockWindow {
    pub(crate) fn new(choices: Rc<TimeChoices>, now: NaiveDateTime, panel: &PanelPreferences) -> Self {
        let mut window = Self {
            base: Window::new("Desktop Clock", layout!("a:c,w:46,h:18"), window::Flags::Sizeable),
            selector: Handle::None, display: Handle::None, closing: false,
        };
        window.add(Label::new("Face", layout!("l:1,t:0,w:4,h:1")));
        let mut selector = ComboBox::new(layout!("l:6,t:0,r:1,h:1"), combobox::Flags::None);
        selector.set_hotkey(key!("Alt+F"));
        for (index, (face, label)) in FACES.iter().enumerate() {
            selector.add(label);
            if *face == choices.get().face { selector.set_index(index as u32); }
        }
        window.selector = window.add(selector);
        window.display = window.add(ClockDisplay {
            base: ControlBase::new(layout!("l:0,t:1,r:0,b:0"), false),
            choices, reading: Reading::new(now, panel),
        });
        window.base.request_focus_for_control(window.selector);
        window
    }
    /// Sample local wall time and panel settings, reporting when a repaint is needed.
    pub(crate) fn refresh(&mut self, now: NaiveDateTime, panel: &PanelPreferences) -> bool {
        let display = self.display;
        self.control_mut(display).is_some_and(|display| display.reading.update(now, panel))
    }
    pub(crate) fn is_closing(&self) -> bool { self.closing }
    pub(crate) fn shutdown(&mut self) { self.closing = true; self.close(); }
}
impl ComboBoxEvents for ClockWindow {
    fn on_selection_changed(&mut self, handle: Handle<ComboBox>) -> EventProcessStatus {
        if handle != self.selector { return EventProcessStatus::Ignored; }
        if let Some(index) = self.control(handle).and_then(ComboBox::index)
            && let Some(&(face, _)) = FACES.get(index as usize)
            && let Some(display) = self.control(self.display) {
            display.choices.set(TimeTools { face, ..display.choices.get() });
            return EventProcessStatus::Processed;
        }
        EventProcessStatus::Ignored
    }
}
impl WindowEvents for ClockWindow {
    fn on_cancel(&mut self) -> ActionRequest { self.closing = true; ActionRequest::Allow }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::UI_LOCK;
    use chrono::NaiveDate;

    fn at(hour: u32, minute: u32, second: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2024, 2, 29).unwrap().and_hms_opt(hour, minute, second).unwrap()
    }
    fn row(surface: &Surface, y: i32) -> String {
        (0..surface.size().width as i32).map(|x| surface.char(x, y).unwrap().code).collect()
    }
    fn rows(surface: &Surface) -> Vec<String> {
        (0..surface.size().height as i32).map(|y| row(surface, y)).collect()
    }
    fn render(face: ClockFace, time: NaiveDateTime, panel: &PanelPreferences, width: u32, height: u32) -> Surface {
        let size = Size::new(width, height);
        let mut surface = Surface::new(width, height);
        Reading::new(time, panel).paint(&mut surface, size, &Theme::new(Themes::Light), face);
        surface
    }
    #[test]
    fn plain_and_seven_segment_faces_show_panel_time_at_midnight_noon_and_quarter_past() {
        for (hour, minute, text, first_hour_row) in [
            (0, 0, "12:00 AM", "  ╻ ╺━┓"), (12, 0, "12:00 PM", "  ╻ ╺━┓"), (15, 15, "03:15 PM", "┏━┓ ╺━┓"),
        ] {
            let panel = PanelPreferences { use_24_hour: false, ..PanelPreferences::default() };
            let time = at(hour, minute, 30);
            let plain = render(ClockFace::Plain, time, &panel, 30, 7);
            assert_eq!(row(&plain, 3).trim(), text);
            let large = render(ClockFace::SevenSegment, time, &panel, 30, 7);
            assert!(row(&large, 1).contains(first_hour_row));
            assert!(row(&large, 5).ends_with(&format!("{}     ", &text[text.len()-2..])));
        }
        let panel = PanelPreferences { show_seconds: true, ..PanelPreferences::default() };
        assert_eq!(row(&render(ClockFace::Plain, at(15, 15, 42), &panel, 9, 1), 0).trim(), "15:15:42");
        let large = render(ClockFace::SevenSegment, at(15, 15, 42), &panel, 27, 5);
        assert_eq!(row(&large, 0), "  ╻ ┏━╸     ╻ ┏━╸   ╻ ╻ ╺━┓");
        assert_eq!(row(&large, 1).matches('•').count(), 2);
    }
    #[test]
    fn analog_dials_mark_twelve_and_distinguish_the_hands_at_fixed_times() {
        let panel = PanelPreferences { show_seconds: true, ..PanelPreferences::default() };
        for face in [ClockFace::Classic, ClockFace::Minimal, ClockFace::Roman] {
            for hour in [0, 12] {
                let dial = render(face, at(hour, 0, 0), &panel, 63, 31);
                if face == ClockFace::Classic { assert!(row(&dial, 0).contains("12")); }
                else if face == ClockFace::Roman {
                    assert_eq!(row(&dial, 0).trim(), "XII");
                    assert!(row(&dial, 15).trim().starts_with("IX"));
                    assert!(row(&dial, 15).ends_with("III"));
                    assert_eq!(row(&dial, 30).trim(), "VI");
                }
                else { assert_eq!(dial.char(31, 0).unwrap().code, '▪'); }
                assert_eq!(dial.char(31, 15).unwrap().code, '●');
                assert_eq!(dial.char(31, 8).unwrap().code, '█');
                assert_eq!(dial.char(31, 4).unwrap().code, '|');
                assert_eq!(dial.char(31, 1).unwrap().code, '·');
            }
            let time = at(3, 15, 30);
            let dial = render(face, time, &panel, 63, 31);
            assert_eq!(dial.char(45, 16).unwrap().code, '█');
            assert_eq!(dial.char(53, 16).unwrap().code, '-');
            assert_eq!(dial.char(31, 29).unwrap().code, '·');
            let without = render(face, time, &PanelPreferences::default(), 63, 31);
            assert_eq!(without.char(53, 15).unwrap().code, '-');
            assert_eq!(without.char(31, 29).unwrap().code, ' ');
        }
    }
    #[test]
    fn roman_numerals_remain_legible_as_the_second_hand_passes() {
        let panel = PanelPreferences { show_seconds: true, ..PanelPreferences::default() };
        for (width, height) in [(19, 9), (27, 13), (43, 21)] {
            for second in 0..60 {
                let dial = render(ClockFace::Roman, at(12, 0, second), &panel, width, height);
                let text = rows(&dial).join("\n");
                let labels: Vec<_> = text.split(|c: char| !c.is_ascii_uppercase()).filter(|label| !label.is_empty()).collect();
                assert_eq!(labels, ["XII", "XI", "I", "X", "II", "IX", "III", "VIII", "IV", "VII", "V", "VI"],
                    "{width}x{height} at second {second}\n{text}");
            }
        }
    }
    #[test]
    fn flip_cards_use_panel_hours_and_only_add_a_seconds_card_when_enabled() {
        let mut panel = PanelPreferences { use_24_hour: false, ..PanelPreferences::default() };
        let midnight = render(ClockFace::Flip, at(0, 5, 43), &panel, 24, 7);
        assert_eq!(row(&midnight, 0), "╭─────────╮  ╭─────────╮");
        assert_eq!(row(&midnight, 3), "├  █  ▄█▀ ┤  ├ █ █ ██▄ ┤");
        assert!(row(&midnight, 6).contains(" AM "));
        panel.show_seconds = true;
        let afternoon = render(ClockFace::Flip, at(12, 5, 43), &panel, 37, 7);
        assert!(row(&afternoon, 3).ends_with("├ ███  ██ ┤"));
        assert!(row(&afternoon, 6).contains(" PM "));
        let small = render(ClockFace::Flip, at(12, 5, 43), &panel, 36, 7);
        assert_eq!(row(&small, 3).trim(), "12:05:43 PM");
    }

    #[test]
    fn binary_lights_show_decimal_digits_with_weights_and_a_readout() {
        let mut panel = PanelPreferences { show_seconds: true, ..PanelPreferences::default() };
        let binary = render(ClockFace::Binary, at(23, 58, 9), &panel, 26, 7);
        assert_eq!(row(&binary, 0).trim(), "HR      MIN     SEC");
        assert_eq!(row(&binary, 1).trim(), "8  ○   ○   ○   ●   ○   ●");
        assert_eq!(row(&binary, 2).trim(), "4  ○   ○   ●   ○   ○   ○");
        assert_eq!(row(&binary, 3).trim(), "2  ●   ●   ○   ○   ○   ○");
        assert_eq!(row(&binary, 4).trim(), "1  ○   ●   ●   ○   ○   ●");
        assert_eq!(row(&binary, 6).trim(), "2   3   5   8   0   9");
        panel.show_seconds = false;
        panel.use_24_hour = false;
        let binary = render(ClockFace::Binary, at(23, 58, 9), &panel, 18, 7);
        assert_eq!(row(&binary, 0).trim(), "PM      MIN");
        assert_eq!(row(&binary, 6).trim(), "1   1   5   8");
    }

    #[test]
    fn words_show_exact_hours_minutes_and_optional_seconds() {
        let mut panel = PanelPreferences { use_24_hour: false, ..PanelPreferences::default() };
        let words = |time, panel: &PanelPreferences| {
            rows(&render(ClockFace::Words, time, panel, 20, 7)).into_iter()
                .map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect::<Vec<_>>()
        };
        assert_eq!(words(at(0, 0, 1), &panel), ["TWELVE", "O'CLOCK", "AM"]);
        assert_eq!(words(at(12, 5, 1), &panel), ["TWELVE", "OH FIVE", "PM"]);
        panel.show_seconds = true;
        assert_eq!(words(at(15, 40, 1), &panel), ["THREE", "FORTY", "PM", "ONE SECOND"]);
        panel.use_24_hour = true;
        assert_eq!(words(at(23, 59, 37), &panel), ["TWENTY-THREE", "FIFTY-NINE", "THIRTY-SEVEN SECONDS"]);
        assert_eq!(words(at(0, 0, 0), &panel), ["ZERO", "HUNDRED", "ZERO SECONDS"]);
    }
    #[test]
    fn pride_clock_grows_to_fit_and_keeps_all_six_bands_in_order() {
        let mut panel = PanelPreferences::default();
        let ink_rows = |surface: &Surface| {
            let mut rows = Vec::new();
            for y in 0..surface.size().height as i32 {
                if let Some(cell) = (0..surface.size().width as i32).filter_map(|x| surface.char(x, y))
                    .find(|cell| matches!(cell.code, '█' | '▀' | '▄')) {
                    rows.push(cell.foreground);
                    assert_eq!(cell.background, Color::RGB(15, 14, 28));
                }
            }
            rows
        };
        let mut compact = ink_rows(&render(ClockFace::Pride, at(11, 11, 0), &panel, 44, 15));
        let large = ink_rows(&render(ClockFace::Pride, at(11, 11, 0), &panel, 90, 30));
        assert!(compact.len() > 5 && large.len() > compact.len());
        compact.dedup();
        assert_eq!(compact, [Color::RGB(255, 68, 84), Color::RGB(255, 145, 40), Color::RGB(255, 223, 61),
            Color::RGB(42, 213, 113), Color::RGB(66, 144, 255), Color::RGB(188, 107, 255)]);
        panel.use_24_hour = false;
        panel.show_seconds = true;
        let midnight = render(ClockFace::Pride, at(0, 0, 0), &panel, 27, 7);
        let noon = render(ClockFace::Pride, at(12, 0, 0), &panel, 27, 7);
        assert_eq!(ink_rows(&midnight), compact);
        assert_eq!(&rows(&midnight)[..6], &rows(&noon)[..6]);
        assert_eq!(row(&midnight, 6).trim(), "AM");
        assert_eq!(row(&noon, 6).trim(), "PM");
        assert_ne!(rows(&noon), rows(&render(ClockFace::Pride, at(12, 0, 1), &panel, 27, 7)));
        assert_eq!(row(&render(ClockFace::Pride, at(12, 0, 1), &panel, 26, 7), 3).trim(), "12:00:01 PM");
    }

    #[test]
    fn resizing_uses_the_control_bounds_and_preserves_the_selected_face() {
        let theme = Theme::new(Themes::DarkGray);
        let reading = Reading::new(at(3, 15, 0), &PanelPreferences::default());
        for (face, _) in FACES {
            if face == ClockFace::Plain { continue; }
            let mut surface = Surface::new(80, 24);
            for size in [Size::new(40, 17), Size::new(12, 3), Size::new(40, 17)] {
                surface.set_origin(5, 2);
                surface.set_clip(5, 2, 5 + size.width as i32 - 1, 2 + size.height as i32 - 1);
                reading.paint(&mut surface, size, &theme, face);
                if size.width == 12 {
                    assert_eq!(surface.char(3, 1).unwrap().code, '0');
                    assert_eq!(surface.char(7, 1).unwrap().code, '5');
                    assert_eq!(surface.char(3, 1).unwrap().foreground, theme.text.enphasized_1.foreground);
                } else {
                    let reference = render(face, at(3, 15, 0), &PanelPreferences::default(), 40, 17);
                    for y in 0..17 { for x in 0..40 {
                        assert_eq!(surface.char(x, y).unwrap().code, reference.char(x, y).unwrap().code);
                    }}
                    assert!(rows(&reference).iter().all(|row| !row.contains("03:15")));
                }
            }
        }
        assert_eq!(row(&render(ClockFace::Classic, at(3, 15, 0), &PanelPreferences::default(), 1, 1), 0), "0");
    }
    #[test]
    fn focused_selector_changes_and_refresh_precision_follow_the_panel() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let choices = Rc::new(TimeChoices::default());
        let mut app = App::debug(80, 24, "Paint.Enable(false)\nKey.Pressed(Down)\nKey.Pressed(Down)").build().unwrap();
        let mut panel = PanelPreferences::default();
        let mut window = ClockWindow::new(choices.clone(), at(12, 0, 0), &panel);
        assert!(!window.refresh(at(12, 0, 7), &panel));
        assert!(window.refresh(at(12, 1, 0), &panel));
        panel.show_seconds = true;
        assert!(window.refresh(at(12, 1, 0), &panel));
        assert!(window.refresh(at(12, 1, 1), &panel));
        assert!(!window.refresh(at(12, 1, 1), &panel));
        app.add_window(window);
        app.run();
        assert_eq!(choices.get().face, ClockFace::Plain);
    }

    #[test]
    fn mouse_selects_a_face_and_reopening_focuses_the_saved_choice() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let choices = Rc::new(TimeChoices::default());
        let mut app = App::debug(46, 18,
            "Paint.Enable(false)\nMouse.Click(15,1,left)\nMouse.Click(15,6,left)").build().unwrap();
        app.add_window(ClockWindow::new(choices.clone(), at(0, 0, 0), &PanelPreferences::default()));
        app.run();
        assert_eq!(choices.get().face, ClockFace::SevenSegment);
        let mut app = App::debug(46, 18, "Paint.Enable(false)\nKey.Pressed(Up)").build().unwrap();
        app.add_window(ClockWindow::new(choices.clone(), at(0, 0, 0), &PanelPreferences::default()));
        app.run();
        assert_eq!(choices.get().face, ClockFace::Plain);
    }
}
