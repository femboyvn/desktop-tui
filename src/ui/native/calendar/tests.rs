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
fn calendar_systems_are_independent_of_the_view_and_the_clock_face() {
    calendar_test(date(2024, 2, 10), Size::new(46, 14), |cal| {
        cal.choices.set(TimeTools { face: ClockFace::Pride, ..cal.choices.get() });
        for (key, system, text) in [
            (key!("L"), CalendarSystem::Vietnamese, "Vietnamese UTC+7  01/01/2024"),
            (key!("C"), CalendarSystem::Chinese, "Chinese UTC+8  01/01/2024"),
            (key!("J"), CalendarSystem::Japanese, "Japanese UTC+9  01/01/2024"),
            (key!("H"), CalendarSystem::Hijri, "Civil Hijri"),
            (key!("B"), CalendarSystem::Hebrew, "1 Adar I 5784"),
            (key!("P"), CalendarSystem::MoonPhases, "New moon"),
        ] {
            assert!(matches!(cal.input(key.into()), EventProcessStatus::Processed));
            for view in VIEWS {
                click(cal, Action::View(view));
                assert_eq!(cal.choices.get(), TimeTools { face: ClockFace::Pride, view, system });
                assert_eq!(cal.selected, cal.today);
                assert!(cal.page.labels.iter().any(|label| label.text.contains(text)), "{view:?} should show {text}");
            }
            click(cal, Action::System(CalendarSystem::Gregorian));
            assert_eq!(cal.system(), CalendarSystem::Gregorian);
            assert!(!cal.page.labels.iter().any(|label| label.text.contains(text)));
        }
        for system in SYSTEMS {
            assert_eq!(cal.system(), system);
            cal.input(key!("S").into());
        }
        assert_eq!(cal.system(), CalendarSystem::Gregorian);
        click(cal, Action::System(CalendarSystem::Hebrew));
        cal.input(key!("G").into());
        assert_eq!(cal.system(), CalendarSystem::Gregorian);
    });
}

#[test]
fn paired_and_stacked_days_open_the_same_date_and_keep_the_leap_month() {
    calendar_test(date(2025, 7, 24), Size::new(41, 15), |cal| {
        click(cal, Action::System(CalendarSystem::Chinese));
        let next = date(2025, 7, 25);
        let (x, y) = position(cal, Action::OpenDay(next));
        for digit in 0..5 { assert_eq!(cal.page.action_at(x + digit, y), Some(Action::OpenDay(next))); }
        let theme = build_theme(&Preferences::default().desktop);
        let mut surface = Surface::new(41, 15);
        OnPaint::on_paint(cal, &mut surface, &theme);
        let pair = (0..5).map(|i| surface.char(x + i, y).unwrap().code).collect::<String>();
        assert_eq!(pair, "25/01");
        assert!(cal.refresh(next));
        assert!(cal.page.labels.iter().any(|label| label.text.contains("01/06/2025 leap")));
        OnResize::on_resize(cal, cal.size, Size::new(38, 13));
        let (x, y) = position(cal, Action::OpenDay(next));
        assert_eq!(cal.page.action_at(x, y + 1), Some(Action::OpenDay(next)));
        let event = MouseEvent::Pressed(MouseEventData { x, y: y + 1, button: MouseButton::Left, modifier: KeyModifier::None });
        OnMouseEvent::on_mouse_event(cal, &event);
        assert_eq!((cal.selected, cal.view(), cal.system()), (next, CalendarView::Day, CalendarSystem::Chinese));
        assert!(cal.page.labels.iter().any(|label| label.text.contains("01/06/2025 leap")));
    });
}

#[test]
fn month_starts_and_touching_secondary_days_remain_distinguishable() {
    calendar_test(date(2025, 1, 13), Size::new(18, 14), |cal| {
        cal.input(key!("L").into());
        let theme = build_theme(&Preferences::default().desktop);
        let mut surface = Surface::new(46, 14);
        OnPaint::on_paint(cal, &mut surface, &theme);
        let (_, y) = position(cal, Action::OpenDay(cal.today));
        for (first, second) in [(4, 5), (12, 13)] {
            let one = surface.char(first, y + 1).unwrap();
            let two = surface.char(second, y + 1).unwrap();
            assert_ne!(one.background, two.background);
        }
        OnResize::on_resize(cal, cal.size, Size::new(46, 14));
        OnPaint::on_paint(cal, &mut surface, &theme);
        let (x, y) = position(cal, Action::OpenDay(date(2025, 1, 29)));
        let first = surface.char(x + 4, y).unwrap();
        assert_eq!(first.code, '1');
        assert_eq!(first.background, theme.button.regular.text.normal.background);
        let (x, y) = position(cal, Action::OpenDay(date(2025, 1, 30)));
        assert_eq!(surface.char(x + 4, y).unwrap().background, theme.text.inactive.background);
    });
}

#[test]
fn stacked_weeks_scroll_together_and_year_and_decade_keep_the_date_context() {
    calendar_test(date(2026, 12, 13), Size::new(38, 13), |cal| {
        cal.input(key!("L").into());
        for view in [CalendarView::Month, CalendarView::Quarter] {
            cal.act(Action::View(view));
            OnMouseEvent::on_mouse_event(cal, &MouseEvent::Wheel(MouseWheelDirection::Up));
            let offset = cal.scroll;
            OnMouseEvent::on_mouse_event(cal, &MouseEvent::Wheel(MouseWheelDirection::Down));
            assert_eq!(cal.scroll, offset + 2);
            let (x, y) = position(cal, Action::OpenDay(cal.today));
            assert_eq!(cal.page.action_at(x, y + 1), Some(Action::OpenDay(cal.today)));
        }
        OnResize::on_resize(cal, cal.size, Size::new(78, 20));
        cal.input(key!("Y").into());
        for month in ["October", "November", "December"] {
            assert!(cal.page.labels.iter().any(|label| label.text == month));
        }
        click(cal, Action::View(CalendarView::Decade));
        assert!(cal.page.labels.iter().any(|label| label.text == "2026-12-13" && label.action == Some(Action::OpenYear(2026))));
        assert!(cal.page.labels.iter().any(|label| label.text == "05/11" && label.action == Some(Action::OpenYear(2026))));
    });
}

#[test]
fn secondary_dates_and_hit_targets_fit_across_calendar_breakpoints() {
    calendar_test(date(2024, 12, 31), Size::new(46, 14), |cal| {
        for (selected, system) in [(cal.today, CalendarSystem::Hebrew), (date(2025, 7, 25), CalendarSystem::Vietnamese),
            (NaiveDate::MIN, CalendarSystem::Japanese), (NaiveDate::MAX, CalendarSystem::Hijri)] {
            cal.select(Some(selected));
            cal.act(Action::System(system));
            for view in VIEWS {
                cal.act(Action::View(view));
                for width in [0, 4, 7, 12, 13, 14, 17, 18, 20, 21, 26, 27, 31, 33, 36, 38, 40, 41, 43, 44, 46, 54, 55, 78, 83, 86, 132] {
                    for height in [5, 14, 24] {
                        OnResize::on_resize(cal, cal.size, Size::new(width, height));
                        let mut occupied = vec![false; (width * height) as usize];
                        for label in &cal.page.labels {
                            assert!((0..height as i32).contains(&label.y));
                            for x in label.x..label.x + label.text.len() as i32 {
                                assert!((0..width as i32).contains(&x));
                                let cell = &mut occupied[(label.y * width as i32 + x) as usize];
                                assert!(!*cell, "{selected} {view:?} {width}x{height} overlap at {x},{} in {}", label.y, label.text);
                                *cell = true;
                            }
                        }
                        if width >= 7 && height >= 14 {
                            for system in SYSTEMS { position(cal, Action::System(system)); }
                        }
                    }
                }
            }
        }
    });
}

#[test]
fn leap_day_and_month_end_clamp_when_browsing_and_switching_views() {
    calendar_test(date(2024, 1, 31), Size::new(48, 18), |cal| {
        cal.choices.set(TimeTools { face: ClockFace::Minimal, view: CalendarView::Month, ..TimeTools::default() });
        click(cal, Action::Period(1));
        assert_eq!(cal.selected, date(2024, 2, 29));
        for view in [CalendarView::Day, CalendarView::Week, CalendarView::Month, CalendarView::Year] {
            click(cal, Action::View(view));
            assert_eq!(cal.selected, date(2024, 2, 29));
            assert_eq!(cal.choices.get(), TimeTools { face: ClockFace::Minimal, view, ..TimeTools::default() });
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
fn fortnight_pairs_iso_weeks_across_new_year_and_stacks_when_narrow() {
    calendar_test(date(2020, 12, 31), Size::new(46, 14), |cal| {
        cal.input(key!("F").into());
        assert_eq!(cal.view(), CalendarView::Fortnight);
        for label in ["28 Dec - 10 Jan", "Week 53, 2020", "Week 01, 2021"] {
            assert!(cal.page.labels.iter().any(|item| item.text == label));
        }
        let first = date(2020, 12, 28);
        let (x, y) = position(cal, Action::OpenDay(first));
        for day in 0..14 {
            let cell = position(cal, Action::OpenDay(shift_days(first, day).unwrap()));
            assert_eq!(cell, (x + day / 7 * 23, y + day % 7));
        }
        cal.input(key!("Right").into());
        assert_eq!(cal.selected, date(2021, 1, 7));
        cal.input(key!("Down").into());
        assert_eq!(cal.selected, date(2021, 1, 8));
        cal.input(key!("PageUp").into());
        assert_eq!(cal.selected, date(2020, 12, 25));
        click(cal, Action::Period(1));
        OnResize::on_resize(cal, cal.size, Size::new(18, 8));
        assert!(cal.scroll > 0);
        position(cal, Action::OpenDay(date(2021, 1, 8)));
        cal.input(key!("Left").into());
        click(cal, Action::OpenDay(date(2021, 1, 1)));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Day, date(2021, 1, 1)));
    });
}

#[test]
fn quarter_has_three_months_and_supports_opening_a_date_or_a_month() {
    calendar_test(date(2024, 1, 31), Size::new(46, 14), |cal| {
        click(cal, Action::View(CalendarView::Quarter));
        assert!(cal.page.labels.iter().any(|label| label.text == "Q1 2024"));
        let months: Vec<_> = cal.page.labels.iter().filter_map(|label| match label.action {
            Some(Action::OpenMonth(month)) => Some(month), _ => None,
        }).collect();
        assert_eq!(months, [1, 2, 3]);
        let (monday, y) = position(cal, Action::OpenDay(date(2024, 1, 1)));
        for day in 0..91 {
            let target = Action::OpenDay(shift_days(date(2024, 1, 1), day).unwrap());
            let (x, row) = position(cal, target);
            assert_eq!((x, row), (monday + day / 7 * 3, y + day % 7));
            assert_eq!(cal.page.action_at(x + 1, row), Some(target));
            assert_eq!(cal.page.action_at(x + 2, row), None);
        }
        click(cal, Action::OpenDay(date(2024, 2, 29)));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Day, date(2024, 2, 29)));
        cal.input(key!("Q").into());
        click(cal, Action::Today);
        cal.input(key!("PageDown").into());
        assert_eq!(cal.selected, date(2024, 4, 30));
        cal.input(key!("Left").into());
        assert_eq!(cal.selected, date(2024, 3, 30));
        OnResize::on_resize(cal, cal.size, Size::new(38, 20));
        position(cal, Action::OpenMonth(3));
        let (monday, y) = position(cal, Action::OpenDay(date(2024, 1, 1)));
        let (tuesday, next) = position(cal, Action::OpenDay(date(2024, 1, 2)));
        assert!(tuesday >= monday + 3);
        assert_eq!(next, y);
        assert_eq!(position(cal, Action::OpenDay(date(2024, 1, 8))), (monday, y + 1));
        assert!(!cal.page.labels.iter().any(|label| label.action == Some(Action::OpenMonth(4))));
        OnResize::on_resize(cal, cal.size, Size::new(38, 9));
        assert!(cal.scroll > 0);
        position(cal, Action::OpenDay(cal.selected));
        assert!(cal.page.labels.iter().any(|label| label.text == "Mo" && label.y == 3));
        OnResize::on_resize(cal, cal.size, Size::new(46, 8));
        position(cal, Action::OpenDay(cal.selected));
        for month in 1..=3 { position(cal, Action::OpenMonth(month)); }
        assert!(cal.page.labels.iter().any(|label| label.text == "Wk" && label.y == 3));
        OnResize::on_resize(cal, cal.size, Size::new(13, 6));
        click(cal, Action::OpenMonth(2));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Month, date(2024, 2, 29)));
    });
}

#[test]
fn decade_grid_marks_leap_years_and_drills_down_with_clamped_dates() {
    calendar_test(date(2024, 2, 29), Size::new(46, 14), |cal| {
        cal.input(key!("X").into());
        assert_eq!(cal.view(), CalendarView::Decade);
        assert!(cal.page.labels.iter().any(|label| label.text == "2020 - 2029"));
        let leap_years: Vec<_> = cal.page.labels.iter().filter(|label| label.text == "366 days")
            .map(|label| label.action.unwrap()).collect();
        assert_eq!(leap_years, [Action::OpenYear(2020), Action::OpenYear(2024), Action::OpenYear(2028)]);
        cal.input(key!("Down").into());
        assert_eq!(cal.selected, date(2029, 2, 28));
        cal.input(key!("Right").into());
        assert_eq!(cal.selected, date(2030, 2, 28));
        position(cal, Action::OpenYear(2039));
        cal.input(key!("T").into());
        cal.input(key!("PageDown").into());
        assert_eq!(cal.selected, date(2034, 2, 28));
        cal.input(key!("Enter").into());
        assert_eq!(cal.view(), CalendarView::Year);
        click(cal, Action::View(CalendarView::Decade));
        click(cal, Action::Today);
        click(cal, Action::OpenYear(2023));
        assert_eq!((cal.view(), cal.selected), (CalendarView::Year, date(2023, 2, 28)));
        cal.input(key!("X").into());
        OnResize::on_resize(cal, cal.size, Size::new(18, 5));
        for _ in 0..3 { cal.input(key!("Down").into()); }
        assert_eq!(cal.selected, date(2029, 2, 28));
        position(cal, Action::OpenYear(2029));
    });
}

#[test]
fn calendar_view_cycle_and_hit_targets_survive_resize_at_date_limits() {
    calendar_test(date(2024, 2, 29), Size::new(46, 14), |cal| {
        cal.input(key!("D").into());
        for view in VIEWS {
            assert_eq!(cal.view(), view);
            assert_eq!(cal.selected, cal.today);
            cal.input(key!("V").into());
        }
        assert_eq!(cal.view(), CalendarView::Day);
        for date in [NaiveDate::MIN, cal.today, NaiveDate::MAX] {
            cal.select(Some(date));
            for view in [CalendarView::Fortnight, CalendarView::Quarter, CalendarView::Decade] {
                cal.act(Action::View(view));
                if date != cal.today {
                    cal.act(Action::Period(if date == NaiveDate::MIN { -1 } else { 1 }));
                    assert_eq!(cal.selected, date);
                }
                for width in 0..=66 {
                    let height = if width == 0 { 0 } else { 14 };
                    OnResize::on_resize(cal, cal.size, Size::new(width, height));
                    let mut occupied = std::collections::HashSet::new();
                    for label in &cal.page.labels {
                        assert!((0..height as i32).contains(&label.y));
                        for x in label.x..label.x + label.text.len() as i32 {
                            assert!((0..width as i32).contains(&x));
                            assert!(occupied.insert((x, label.y)), "overlap in {view:?} at {date} width {width}");
                            assert_eq!(cal.page.action_at(x, label.y), label.action);
                        }
                    }
                    if width >= 7 {
                        for target in VIEWS { position(cal, Action::View(target)); }
                        position(cal, Action::Period(1));
                        position(cal, Action::Today);
                        position(cal, Action::Period(-1));
                    }
                }
            }
        }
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
    choices.set(TimeTools { face: ClockFace::Plain, view: CalendarView::Week, ..TimeTools::default() });
    app.add_window(CalendarWindow::new(choices.clone(), date(2025, 1, 1)));
    app.run();
    assert_eq!(choices.get(), TimeTools { face: ClockFace::Plain, view: CalendarView::Day, ..TimeTools::default() });
}
