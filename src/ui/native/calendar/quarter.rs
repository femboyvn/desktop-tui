use super::{Action, CalendarControl, Geometry, Page, Style, WEEKDAYS, month_start, shift_days, shift_months, weekday};
use appcui::prelude::Point;
use chrono::{Datelike, NaiveDate};

// A quarter spans at most 14 ISO weeks. Keep a blank cell between dates,
// turning the table on its side when all 14 week columns won't fit.
const WEEKS_ACROSS: i32 = 3 + 14 * 3 - 1;
const DAYS_ACROSS: i32 = 7 + 7 * 3 - 1;

fn first_day(date: NaiveDate) -> NaiveDate {
    month_start(date).with_month0(date.month0() / 3 * 3).expect("the first month of the quarter exists")
}

fn last_day(first: NaiveDate) -> NaiveDate {
    shift_months(first, 3).and_then(|next| next.pred_opt()).unwrap_or(NaiveDate::MAX)
}

fn week_index(first: NaiveDate, date: NaiveDate) -> i32 {
    (weekday(first) + (date - first).num_days() as i32) / 7
}

pub(super) fn heading_rows(width: i32) -> i32 {
    if width >= WEEKS_ACROSS { 2 } else { i32::from(width >= DAYS_ACROSS) }
}

pub(super) fn rows(date: NaiveDate, width: i32) -> i32 {
    if width < DAYS_ACROSS { return 3; }
    if width >= WEEKS_ACROSS { return 7; }
    let first = first_day(date);
    week_index(first, last_day(first)) + 1
}

pub(super) fn selected_row(date: NaiveDate, width: i32) -> i32 {
    if width < DAYS_ACROSS { return date.month0() as i32 % 3; }
    if width >= WEEKS_ACROSS { return weekday(date); }
    week_index(first_day(date), date)
}

fn week_x(width: i32, week: i32) -> i32 { 3 + week * ((width - 2) / 14).min(7) }
fn day_x(width: i32, day: i32) -> i32 { 7 + day * ((width - 6) / 7).min(5) }

impl CalendarControl {
    fn quarter_month(&self, page: &mut Page, month: NaiveDate, x: i32, y: i32, format: &str) {
        let mark = Style::Mark { selected: month == month_start(self.selected), today: month == month_start(self.today) };
        page.put(x, y, &month.format(format).to_string(), mark, Some(Action::OpenMonth(month.month())));
    }

    pub(super) fn quarter_headings(&self, page: &mut Page, geometry: Geometry) {
        let width = geometry.width;
        if width < DAYS_ACROSS { return; }
        page.put(12, geometry.title_y, &self.selected.format("%a %d %b").to_string(), Style::Muted, None);
        let y = geometry.body_y - 1;
        if width >= WEEKS_ACROSS {
            let first = first_day(self.selected);
            for index in 0..3 {
                if let Some(month) = first.with_month(first.month() + index) {
                    self.quarter_month(page, month, week_x(width, week_index(first, month)), y - 1, "%B");
                }
            }
            page.put(0, y, "Wk", Style::Heading, None);
            for week in 0..=week_index(first, last_day(first)) {
                if let Some(date) = shift_days(first, (week * 7 - weekday(first)).max(0)) {
                    page.put(week_x(width, week), y, &date.format("%V").to_string(), Style::Heading, None);
                }
            }
        } else {
            page.put(4, y, "Wk", Style::Heading, None);
            for (day, name) in WEEKDAYS.iter().enumerate() {
                page.put(day_x(width, day as i32), y, name, Style::Heading, None);
            }
        }
    }

    pub(super) fn quarter_row(&self, page: &mut Page, geometry: Geometry, line: i32, y: i32) {
        let width = geometry.width;
        let first = first_day(self.selected);
        let row = line / geometry.grid.lines();
        if width < DAYS_ACROSS {
            if let Some(month) = first.with_month(first.month() + row as u32) {
                let mark = Style::Mark { selected: month == month_start(self.selected), today: month == month_start(self.today) };
                self.month_label(page, Point::new(0, y), month, mark, true);
            }
            return;
        }
        let last = last_day(first);
        let across = width >= WEEKS_ACROSS;
        let primary = line % geometry.grid.lines() == 0;
        if across && primary {
            page.put(0, y, WEEKDAYS[row as usize], Style::Heading, None);
        } else if !across && primary && let Some(date) = shift_days(first, (row * 7 - weekday(first)).max(0)) {
            page.put(4, y, &date.format("%V").to_string(), Style::Heading, None);
        }
        let columns = if across { week_index(first, last) + 1 } else { 7 };
        for column in 0..columns {
            let (week, day, x) = if across { (column, row, week_x(width, column)) } else { (row, column, day_x(width, column)) };
            let Some(date) = shift_days(first, week * 7 + day - weekday(first)) else { continue; };
            if date < first || date > last { continue; }
            if !across && primary && date.day() == 1 { self.quarter_month(page, date, 0, y, "%b"); }
            // Alternating month colors separate dates in weeks that cross a month boundary.
            let style = if date.month() == first.month() + 1 && date != self.selected && date != self.today {
                Style::Muted
            } else { self.mark(date) };
            self.day_cell(page, Point::new(x, y), date, style, geometry.grid.part(line));
        }
    }
}
