use super::*;
use crate::config::preferences::{Preferences, Rgb};
use crate::config::time_tools::{ClockFace, TimeTools};
use crate::test_support::UI_LOCK;
use crate::ui::theme::build_theme;

fn date(year: i32, month: u32, day: u32) -> NaiveDate { NaiveDate::from_ymd_opt(year, month, day).unwrap() }

fn calendar_test(today: NaiveDate, size: Size, test: impl FnOnce(&mut CalendarControl)) {
    let _ui_lock = UI_LOCK.lock().unwrap();
    let app = App::debug(80, 24, "Paint.Enable(false)").build().unwrap();
    let mut calendar = CalendarControl::new(Rc::new(TimeChoices::default()), today);
    OnResize::on_resize(&mut calendar, Size::default(), size);
    test(&mut calendar);
    app.run();
}

fn position(calendar: &CalendarControl, action: Action) -> (i32, i32) {
    let label = calendar.page.labels.iter().find(|label| label.action == Some(action)).unwrap_or_else(|| panic!("missing {action:?}"));
    (label.x, label.y)
}

fn click(calendar: &mut CalendarControl, action: Action) {
    let (x, y) = position(calendar, action);
    let event = MouseEvent::Pressed(MouseEventData { x, y, button: MouseButton::Left, modifier: KeyModifier::None });
    assert!(matches!(OnMouseEvent::on_mouse_event(calendar, &event), EventProcessStatus::Processed));
}

#[test]
fn leap_day_and_month_end_clamp_when_browsing_and_switching_views() {
    calendar_test(date(2024, 1, 31), Size::new(48, 18), |cal| {
        cal.choices.set(TimeTools { face: ClockFace::Minimal, view: CalendarView::Month });
        click(cal, Action::Period(1));
        assert_eq!(cal.selected, date(2024, 2, 29));
        for view in [CalendarView::Day, CalendarView::Week, CalendarView::Month, CalendarView::Year] {
            click(cal, Action::View(view));
            assert_eq!(cal.selected, date(2024, 2, 29));
            assert_eq!(cal.choices.get(), TimeTools { face: ClockFace::Minimal, view });
        }
        cal.input(key!("PageDown").into());
        assert_eq!(cal.selected, date(2025, 2, 28));
        cal.input(key!("T").into());
        cal.input(key!("Left").into());
        assert_eq!(cal.selected, date(2023, 12, 31));
        while cal.scroll > 0 { OnMouseEvent::on_mouse_event(cal, &MouseEvent::Wheel(MouseWheelDirection::Up)); }
        click(cal, Action::OpenMonth(2));
        assert_eq!((cal.selected, cal.view()), (date(2023, 2, 28), CalendarView::Month));
        click(cal, Action::Period(-1));
        assert_eq!(cal.selected, date(2023, 1, 28));
    });
}

#[test]
fn monday_first_grid_reaches_the_sixth_row_and_opens_the_clicked_date() {
    calendar_test(date(2021, 8, 1), Size::new(38, 14), |cal| {
        let (x, y) = position(cal, Action::OpenDay(date(2021, 8, 1)));
        let (monday_x, last_y) = position(cal, Action::OpenDay(date(2021, 8, 30)));
        assert_eq!((x - monday_x, last_y - y), (30, 5));
        let headings: Vec<_> = cal.page.labels.iter().filter(|label| label.y == y - 1).map(|label| label.text.as_str()).collect();
        assert_eq!(headings, WEEKDAYS);
        cal.input(key!("Down").into());
        assert_eq!(cal.selected, date(2021, 8, 8));
        cal.input(key!("Up").into());
        cal.input(key!("Left").into());
        assert_eq!(cal.selected, date(2021, 7, 31));
        click(cal, Action::Today);
        click(cal, Action::OpenDay(date(2021, 8, 31)));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Day, date(2021, 8, 31)));
        let labels: Vec<_> = cal.page.labels.iter().map(|label| label.text.as_str()).collect();
        for line in ["Tuesday", "August 31, 2021", "Day 243 of year", "ISO week 35"] { assert!(labels.contains(&line)); }
        cal.input(key!("PageUp").into());
        assert_eq!(cal.selected, date(2021, 8, 30));
    });
}

#[test]
fn iso_week_crossing_new_year_shows_all_seven_dates_and_opens_day() {
    calendar_test(date(2025, 1, 1), Size::new(42, 15), |cal| {
        cal.input(key!("W").into());
        let rows: Vec<_> = cal.page.labels.iter().filter(|label| matches!(label.action, Some(Action::OpenDay(_))))
            .map(|label| label.text.as_str()).collect();
        assert_eq!(rows, ["Mon 30 Dec 2024", "Tue 31 Dec 2024", "Wed 01 Jan 2025", "Thu 02 Jan 2025", "Fri 03 Jan 2025", "Sat 04 Jan 2025", "Sun 05 Jan 2025"]);
        assert!(cal.page.labels.iter().any(|label| label.text == "ISO week 01, 2025"));
        cal.input(key!("PageUp").into());
        assert_eq!(cal.selected, date(2024, 12, 25));
        click(cal, Action::Period(1));
        click(cal, Action::OpenDay(date(2024, 12, 31)));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Day, date(2024, 12, 31)));
    });
}

#[test]
fn midnight_advance_follows_today_and_preserves_a_browsed_date() {
    calendar_test(date(2024, 2, 28), Size::new(42, 15), |cal| {
        assert!(cal.refresh(date(2024, 2, 29)));
        assert_eq!(cal.selected, date(2024, 2, 29));
        assert!(!cal.refresh(date(2024, 2, 29)));
        cal.input(key!("Right").into());
        assert_eq!(cal.selected, date(2024, 3, 1));
        assert!(cal.refresh(date(2024, 3, 1)));
        assert!(cal.refresh(date(2024, 3, 2)));
        assert_eq!(cal.selected, date(2024, 3, 1), "a browsed date stays pinned as the system date passes it");
        cal.input(key!("D").into());
        assert!(!cal.refresh(date(2024, 3, 3)), "nothing changed on the browsed Day page");
        click(cal, Action::Today);
        assert!(cal.refresh(date(2024, 3, 4)));
        assert_eq!(cal.selected, date(2024, 3, 4));
    });
}

#[test]
fn narrow_year_list_scrolls_to_every_month_using_mouse_and_keyboard() {
    calendar_test(date(2024, 1, 31), Size::new(18, 7), |cal| {
        click(cal, Action::View(CalendarView::Year));
        for month in 1..=12 {
            while !cal.page.labels.iter().any(|label| label.action == Some(Action::OpenMonth(month))) {
                let old_scroll = cal.scroll;
                OnMouseEvent::on_mouse_event(cal, &MouseEvent::Wheel(MouseWheelDirection::Down));
                assert!(cal.scroll > old_scroll, "month {month} must be reachable");
            }
            click(cal, Action::OpenMonth(month));
            assert_eq!((cal.view(), cal.selected.month()), (CalendarView::Month, month));
            cal.input(key!("Y").into());
        }
        for month in (1..12).rev() {
            cal.input(key!("Left").into());
            assert_eq!(cal.selected.month(), month);
            position(cal, Action::OpenMonth(month));
        }
        cal.input(key!("Down").into());
        cal.input(key!("Enter").into());
        assert_eq!((cal.view(), cal.selected), (CalendarView::Month, date(2024, 2, 29)));
    });
}

#[test]
fn year_mini_months_wrap_to_width_scroll_and_reflow_on_resize() {
    calendar_test(date(2025, 1, 1), Size::new(44, 13), |cal| {
        cal.input(key!("Y").into());
        let jan = position(cal, Action::OpenMonth(1));
        let feb = position(cal, Action::OpenMonth(2));
        let mar = position(cal, Action::OpenMonth(3));
        assert_eq!((feb.0 - jan.0, feb.1), (22, jan.1));
        assert_eq!(mar, (jan.0, jan.1 + 9));
        assert!(cal.page.labels.iter().any(|label| label.action == Some(Action::OpenMonth(1)) && label.text == "31"));
        OnMouseEvent::on_mouse_event(cal, &MouseEvent::Wheel(MouseWheelDirection::Down));
        assert_eq!(cal.scroll, 1);
        OnResize::on_resize(cal, cal.size, Size::new(66, 15));
        assert_eq!(position(cal, Action::OpenMonth(3)), (44, 2));
        cal.input(key!("Down").into());
        assert_eq!(cal.selected.month(), 4);
        OnResize::on_resize(cal, cal.size, Size::new(18, 7));
        click(cal, Action::OpenMonth(4));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Month, date(2025, 4, 1)));
    });
}

#[test]
fn compact_month_separates_weekdays_and_keeps_each_pair_of_digits_clickable() {
    calendar_test(date(2025, 1, 13), Size::new(18, 9), |cal| {
        let theme = build_theme(&Preferences::default().desktop);
        let mut surface = Surface::new(18, 9);
        OnPaint::on_paint(cal, &mut surface, &theme);
        let row = |y| (0..18).map(|x| surface.char(x, y).unwrap().code).collect::<String>();
        let (_, y) = position(cal, Action::OpenDay(cal.today));
        assert_eq!(row(3), " M  T W  T  F S  S");
        assert_eq!(row(y), "13 1415 16 1718 19");
        // Tuesday/Wednesday and Friday/Saturday directly touch in 18 columns.
        for (first, second) in [(4, 5), (12, 13)] {
            assert_ne!(surface.char(first, y).unwrap().foreground, surface.char(second, y).unwrap().foreground);
        }
        for (day, x) in (13..=19).zip([0, 3, 5, 8, 11, 13, 16]) {
            for digit in [x, x + 1] {
                assert_eq!(cal.page.action_at(digit, y), Some(Action::OpenDay(date(2025, 1, day))));
            }
        }
        for gap in [2, 7, 10, 15] { assert!(cal.page.action_at(gap, y).is_none()); }
    });
}

#[test]
fn paint_uses_calendar_bounds_and_combines_today_with_the_selection_palette() {
    calendar_test(date(2025, 1, 1), Size::new(18, 9), |cal| {
        let mut prefs = Preferences::default();
        prefs.desktop.selection = Rgb(10, 20, 30);
        let theme = build_theme(&prefs.desktop);
        let mut surface = Surface::new(80, 24);
        surface.clear(Character::new('#', Color::White, Color::Black, CharFlags::None));
        OnPaint::on_paint(cal, &mut surface, &theme);
        let (x, y) = position(cal, Action::OpenDay(cal.today));
        let today = surface.char(x + 1, y).unwrap();
        assert_eq!(today.code, '1');
        assert_eq!(today.background, prefs.desktop.selection.color());
        assert!(today.flags.contains(CharFlags::Underline));
        assert_eq!(surface.char(18, 0).unwrap().code, '#');
        assert_eq!(surface.char(0, 9).unwrap().code, '#');
        cal.input(key!("Right").into());
        OnPaint::on_paint(cal, &mut surface, &theme);
        let today = surface.char(x + 1, y).unwrap();
        assert!(today.flags.contains(CharFlags::Underline));
        assert_eq!(today.background, prefs.desktop.surface.color());
        let (x, y) = position(cal, Action::OpenDay(cal.selected));
        let selected = surface.char(x + 1, y).unwrap();
        assert!(!selected.flags.contains(CharFlags::Underline));
        assert_eq!(selected.background, prefs.desktop.selection.color());
        assert!(cal.page.action_at(18, 2).is_none());
    });
}

#[test]
fn appcui_window_delivers_keyboard_view_changes_and_preserves_clock_choice() {
    let _ui_lock = UI_LOCK.lock().unwrap();
    let mut app = App::debug(80, 24, "Paint.Enable(false)\nKey.Pressed(Y)\nKey.Pressed(Right)\nKey.Pressed(Enter)\nKey.Pressed(D)\nKey.Pressed(Escape)").build().unwrap();
    let choices = Rc::new(TimeChoices::default());
    choices.set(TimeTools { face: ClockFace::Plain, view: CalendarView::Week });
    app.add_window(CalendarWindow::new(choices.clone(), date(2025, 1, 1)));
    app.run();
    assert_eq!(choices.get(), TimeTools { face: ClockFace::Plain, view: CalendarView::Day });
}
