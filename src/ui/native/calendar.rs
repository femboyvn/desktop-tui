use crate::config::time_tools::{CalendarSystem, CalendarView, TimeChoices};
use crate::runtime::calendar::Almanac;
use appcui::prelude::*;
use chrono::{Datelike, Months, NaiveDate, TimeDelta};
use std::rc::Rc;

mod quarter;
mod systems;
use systems::{Grid, SYSTEMS};

const VIEWS: [CalendarView; 7] = [
    CalendarView::Day, CalendarView::Week, CalendarView::Fortnight, CalendarView::Month,
    CalendarView::Quarter, CalendarView::Year, CalendarView::Decade,
];
const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MINI_WIDTH: i32 = 21;

fn shift_months(date: NaiveDate, months: i32) -> Option<NaiveDate> {
    let count = Months::new(months.unsigned_abs());
    if months < 0 { date.checked_sub_months(count) } else { date.checked_add_months(count) }
}

fn shift_days(date: NaiveDate, days: i32) -> Option<NaiveDate> {
    date.checked_add_signed(TimeDelta::days(i64::from(days)))
}

fn weekday(date: NaiveDate) -> i32 { date.weekday().num_days_from_monday() as i32 }

// Pair consecutive Monday-first weeks continuously, including across ISO week 53.
fn fortnight_day(date: NaiveDate) -> i32 { (date.num_days_from_ce() - 1).rem_euclid(14) }

fn decade_start(date: NaiveDate) -> i32 { date.year().div_euclid(10) * 10 }

fn month_start(date: NaiveDate) -> NaiveDate { date.with_day(1).expect("every month has a first day") }

fn month_row(date: NaiveDate) -> i32 { (weekday(month_start(date)) + date.day0() as i32) / 7 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { View(CalendarView), System(CalendarSystem), Period(i32), Today, OpenDay(NaiveDate), OpenMonth(u32), OpenYear(i32) }

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style { Normal, Muted, Heading, Button, Mark { selected: bool, today: bool } }
impl Style {
    fn attribute(self, theme: &Theme) -> CharAttribute {
        match self {
            Self::Normal => theme.text.normal,
            Self::Muted => theme.text.inactive,
            Self::Heading => {
                let mut attr = theme.text.normal;
                attr.flags |= CharFlags::Bold;
                attr
            }
            Self::Button => theme.button.regular.text.normal,
            Self::Mark { selected, today } => {
                let mut attr = if selected { theme.list_current_item.selected } else { theme.text.normal };
                if selected { attr.flags |= CharFlags::Bold; }
                if today { attr.flags |= CharFlags::Underline; }
                attr
            }
        }
    }
}

#[derive(PartialEq, Eq)]
struct Label { x: i32, y: i32, text: String, style: Style, action: Option<Action> }

// The same clipped labels drive painting and hit testing. All labels are ASCII,
// including chrono's default English month and weekday names.
#[derive(Default, PartialEq, Eq)]
struct Page { width: i32, height: i32, labels: Vec<Label> }
impl Page {
    fn put(&mut self, x: i32, y: i32, text: &str, style: Style, action: Option<Action>) {
        if !(0..self.height).contains(&y) || x >= self.width { return; }
        let start = (-x).clamp(0, text.len() as i32) as usize;
        let end = (self.width - x).min(text.len() as i32) as usize;
        if start < end {
            self.labels.push(Label { x: x.max(0), y, text: text[start..end].into(), style, action });
        }
    }
    fn action_at(&self, x: i32, y: i32) -> Option<Action> {
        self.labels.iter().find(|label| label.y == y && (label.x..label.x + label.text.len() as i32).contains(&x))?.action
    }
}

#[derive(Clone, Copy)]
struct Geometry {
    width: i32, height: i32, title_y: i32, body_y: i32, columns: i32, month_list: bool,
    grid: Grid, footer: i32,
}
impl Geometry {
    fn new(size: Size, view: CalendarView, system: CalendarSystem) -> Self {
        let width = size.width.min(u16::MAX.into()) as i32;
        let height = size.height.min(u16::MAX.into()) as i32;
        // Reserve the longest possible caption, including chrono's signed
        // six-digit years, then share the line with navigation when it fits.
        let caption = match view {
            CalendarView::Day => 9, CalendarView::Week => 20, CalendarView::Fortnight => 15,
            CalendarView::Month | CalendarView::Decade => 17, CalendarView::Quarter => 22, CalendarView::Year => 7,
        };
        let title_y = if width >= caption + 20 { 1 } else { 2 };
        let headings = match view {
            CalendarView::Month => 1,
            CalendarView::Quarter => quarter::heading_rows(width),
            _ => 0,
        };
        let body_y = title_y + 1 + headings;
        let secondary = system != CalendarSystem::Gregorian;
        // Leave at least one body row. In a short window the selected reading
        // takes priority over the clickable system selector.
        let footer = (height - body_y - 1).clamp(0, 1 + i32::from(secondary && view != CalendarView::Day));
        let grid = Grid::fit(secondary, view, width, height - body_y - footer);
        let columns = match view {
            CalendarView::Fortnight => if width >= 33 { 2 } else { 1 },
            CalendarView::Quarter => 3,
            CalendarView::Decade => (width / if secondary { 11 } else { 9 }).clamp(1, 5),
            _ => ((width + 1) / (grid.mini_width() + 1)).clamp(1, 12),
        };
        Self { width, height, title_y, body_y, columns, month_list: width < MINI_WIDTH, grid, footer }
    }
    fn visible_rows(self) -> i32 { (self.height - self.body_y - self.footer).max(0) }
    fn month_pitch(self) -> i32 { if self.month_list { 1 } else { 3 + 6 * self.grid.lines() } }
    fn month_top(self, month0: u32) -> i32 { month0 as i32 / self.columns * self.month_pitch() }
    fn year_rows(self) -> i32 { self.month_top(11) + (self.month_pitch() - 1).max(1) }
    fn decade_rows(self) -> i32 { 9 / self.columns + 1 }
    fn year_pitch(self) -> i32 {
        if self.width >= 8 && self.visible_rows() >= self.decade_rows() * 3 - 1 { 3 } else { 1 }
    }
}

#[CustomControl(overwrite = OnPaint+OnKeyPressed+OnMouseEvent+OnResize)]
struct CalendarControl {
    choices: Rc<TimeChoices>, today: NaiveDate, selected: NaiveDate, following_today: bool,
    size: Size, scroll: i32, page: Page, almanac: Almanac,
}
impl CalendarControl {
    fn new(choices: Rc<TimeChoices>, today: NaiveDate) -> Self {
        Self { base: ControlBase::new(Layout::fill(), true), choices, today, selected: today, following_today: true,
            size: Size::default(), scroll: 0, page: Page::default(), almanac: Almanac::default() }
    }
    fn view(&self) -> CalendarView { self.choices.get().view }
    fn system(&self) -> CalendarSystem { self.choices.get().system }
    fn geometry(&self) -> Geometry { Geometry::new(self.size, self.view(), self.system()) }
    fn set_view(&mut self, view: CalendarView) {
        let mut tools = self.choices.get();
        if tools.view != view {
            tools.view = view;
            self.choices.set(tools);
            self.scroll = 0;
        }
    }
    fn select(&mut self, date: Option<NaiveDate>) {
        if let Some(date) = date {
            self.selected = date;
            self.following_today = date == self.today;
        }
    }
    fn act(&mut self, action: Action) {
        match action {
            Action::View(view) => self.set_view(view),
            Action::System(system) => {
                let mut tools = self.choices.get();
                tools.system = system;
                self.choices.set(tools);
            }
            Action::Today => self.select(Some(self.today)),
            Action::OpenDay(date) => { self.select(Some(date)); self.set_view(CalendarView::Day); }
            Action::OpenMonth(month) => {
                self.select(shift_months(self.selected, month as i32 - self.selected.month() as i32));
                self.set_view(CalendarView::Month);
            }
            Action::OpenYear(year) => {
                self.select(shift_months(self.selected, (year - self.selected.year()) * 12));
                self.set_view(CalendarView::Year);
            }
            Action::Period(step) => self.select(match self.view() {
                CalendarView::Day => shift_days(self.selected, step),
                CalendarView::Week => shift_days(self.selected, step * 7),
                CalendarView::Fortnight => shift_days(self.selected, step * 14),
                CalendarView::Month => shift_months(self.selected, step),
                CalendarView::Quarter => shift_months(self.selected, step * 3),
                CalendarView::Year => shift_months(self.selected, step * 12),
                CalendarView::Decade => shift_months(self.selected, step * 120),
            }),
        }
        self.rebuild(true);
    }
    fn refresh(&mut self, today: NaiveDate) -> bool {
        if today == self.today { return false; }
        let old_page = std::mem::take(&mut self.page);
        self.today = today;
        if self.following_today { self.selected = today; }
        self.rebuild(self.following_today);
        self.page != old_page
    }
    fn rows(&self, geometry: Geometry) -> i32 {
        match self.view() {
            CalendarView::Day => 3 + i32::from(self.system() != CalendarSystem::Gregorian),
            CalendarView::Week => 7,
            CalendarView::Fortnight => 16 / geometry.columns,
            CalendarView::Month => {
                let last = (28..=31).rev().find_map(|day| self.selected.with_day(day)).expect("every month has 28 days");
                (month_row(last) + 1) * geometry.grid.lines()
            }
            CalendarView::Quarter => quarter::rows(self.selected, geometry.width) * geometry.grid.lines(),
            CalendarView::Year => geometry.year_rows(),
            CalendarView::Decade if geometry.year_pitch() > 1 => geometry.decade_rows() * 3 - 1,
            CalendarView::Decade => geometry.decade_rows(),
        }
    }
    fn selected_rows(&self, geometry: Geometry) -> (i32, i32) {
        let first = match self.view() {
            CalendarView::Day => 0,
            CalendarView::Week => weekday(self.selected),
            CalendarView::Fortnight => fortnight_day(self.selected) / 7 / geometry.columns * 8 + 1 + weekday(self.selected),
            CalendarView::Month => month_row(self.selected) * geometry.grid.lines(),
            CalendarView::Quarter => quarter::selected_row(self.selected, geometry.width) * geometry.grid.lines(),
            CalendarView::Year => geometry.month_top(self.selected.month0()),
            CalendarView::Decade => self.selected.year().rem_euclid(10) / geometry.columns * geometry.year_pitch(),
        };
        let last = match self.view() {
            CalendarView::Day if self.system() != CalendarSystem::Gregorian => 1,
            CalendarView::Month | CalendarView::Quarter => first + geometry.grid.lines() - 1,
            CalendarView::Year if !geometry.month_list && geometry.visible_rows() < geometry.month_pitch() - 1 => {
                let week = first + 2 + month_row(self.selected) * geometry.grid.lines();
                return (week, week + geometry.grid.lines() - 1);
            }
            CalendarView::Year if !geometry.month_list => first + geometry.month_pitch() - 2,
            CalendarView::Decade if geometry.year_pitch() > 1 => first + 1,
            _ => first,
        };
        (first, last)
    }
    fn rebuild(&mut self, reveal: bool) {
        let geometry = self.geometry();
        let rows = self.rows(geometry);
        let mut visible = geometry.visible_rows();
        if matches!(self.view(), CalendarView::Month | CalendarView::Quarter) {
            visible -= visible % geometry.grid.lines();
        }
        if reveal && visible > 0 {
            let (first, last) = self.selected_rows(geometry);
            self.scroll = self.scroll.clamp((last + 1 - visible).min(first), first);
        }
        let mut limit = (rows - visible).max(0);
        let pitch = geometry.month_pitch();
        if self.view() == CalendarView::Year && !geometry.month_list && visible >= pitch - 1 {
            // Allow the last group of months to start with its heading even
            // if the viewport cannot fit another complete group above it.
            limit = (limit + pitch - 1) / pitch * pitch;
            if reveal { self.scroll = (self.scroll.max(0) + pitch - 1) / pitch * pitch; }
        }
        self.scroll = self.scroll.clamp(0, limit);
        if matches!(self.view(), CalendarView::Month | CalendarView::Quarter) {
            self.scroll -= self.scroll % geometry.grid.lines();
        }
        let mut page = Page { width: geometry.width, height: geometry.height, labels: Vec::new() };
        self.toolbar(&mut page, geometry);
        self.system_footer(&mut page, geometry);
        let title = match self.view() {
            CalendarView::Day => self.selected.format("%A").to_string(),
            CalendarView::Week => format!("ISO week {:02}, {}", self.selected.iso_week().week(), self.selected.iso_week().year()),
            CalendarView::Fortnight => {
                let day = fortnight_day(self.selected);
                let start = shift_days(self.selected, -day).unwrap_or(NaiveDate::MIN);
                let end = shift_days(self.selected, 13 - day).unwrap_or(NaiveDate::MAX);
                format!("{} - {}", start.format("%d %b"), end.format("%d %b"))
            }
            CalendarView::Month => self.selected.format("%B %Y").to_string(),
            CalendarView::Quarter => format!("Q{} {}", self.selected.month0() / 3 + 1, self.selected.year()),
            CalendarView::Year => self.selected.year().to_string(),
            CalendarView::Decade => format!("{} - {}", decade_start(self.selected), decade_start(self.selected) + 9),
        };
        page.put(0, geometry.title_y, &title, Style::Heading, None);
        let grid_width = if geometry.grid == Grid::Paired { geometry.width.min(56) } else { geometry.width.clamp(14, 35) };
        // When even two cells per weekday cannot fit, keep the selected column visible.
        let left = if geometry.width < 14 { (geometry.width - (weekday(self.selected) + 1) * 2).min(0) }
            else { (geometry.width - grid_width) / 2 };
        if self.view() == CalendarView::Month {
            self.grid_row(&mut page, month_start(self.selected), Point::new(left, geometry.body_y - 1), grid_width, -1, geometry.grid);
        } else if self.view() == CalendarView::Quarter {
            self.quarter_headings(&mut page, geometry);
        }
        for row in self.scroll..(self.scroll + visible).min(rows) {
            let y = geometry.body_y + row - self.scroll;
            match self.view() {
                CalendarView::Day => {
                    let secondary = self.system() != CalendarSystem::Gregorian;
                    if row == 1 && secondary {
                        self.reading_line(&mut page, y, false);
                        continue;
                    }
                    let label = match row - i32::from(secondary && row > 1) {
                        0 => {
                            let full = self.selected.format("%B %-d, %Y").to_string();
                            if full.len() <= geometry.width as usize { full } else { self.selected.to_string() }
                        }
                        1 => format!("Day {} of year", self.selected.ordinal()),
                        _ => format!("ISO week {:02}", self.selected.iso_week().week()),
                    };
                    page.put(0, y, &label, if row == 0 { self.mark(self.selected) } else { Style::Normal }, None);
                }
                CalendarView::Week => if let Some(date) = shift_days(self.selected, row - weekday(self.selected)) {
                    self.week_day(&mut page, date, Point::new(0, y), geometry.width);
                },
                CalendarView::Fortnight => self.fortnight_row(&mut page, geometry, row, y),
                CalendarView::Month => self.grid_row(&mut page, month_start(self.selected), Point::new(left, y), grid_width, row, geometry.grid),
                CalendarView::Quarter => self.quarter_row(&mut page, geometry, row, y),
                CalendarView::Year => self.year_row(&mut page, geometry, row, y),
                CalendarView::Decade => self.decade_row(&mut page, geometry, row, y),
            }
        }
        self.page = page;
    }
    fn mark(&self, date: NaiveDate) -> Style { Style::Mark { selected: date == self.selected, today: date == self.today } }
    fn toolbar(&self, page: &mut Page, geometry: Geometry) {
        let width = geometry.width;
        let names = match width {
            44.. => ["Day", "Week", "Fortnight", "Month", "Quarter", "Year", "Decade"],
            32.. => ["Day", "Week", "2wk", "Month", "Qtr", "Year", "10yr"],
            24.. => ["Day", "Wk", "2wk", "Mo", "Qtr", "Yr", "10y"],
            17.. => ["D", "W", "2wk", "M", "Q", "Y", "10y"],
            _ => ["D", "W", "F", "M", "Q", "Y", "X"],
        };
        let mut x = 0;
        if width >= 49 {
            page.put(0, 0, "View", Style::Heading, None);
            x = 5;
        }
        for (name, view) in names.into_iter().zip(VIEWS) {
            let style = if view == self.view() { Style::Mark { selected: true, today: false } } else { Style::Button };
            page.put(x, 0, name, style, Some(Action::View(view)));
            x += name.len() as i32 + i32::from(width >= 13);
        }
        // At the default size, navigation shares the title line with the date.
        x = if geometry.title_y == 1 { width - 19 } else { 0 };
        let names = if width >= 19 { ["Previous", "Today", "Next"] }
            else if width >= 9 { ["<", "Today", ">"] } else { ["<", "T", ">"] };
        for (name, action) in names.into_iter().zip([Action::Period(-1), Action::Today, Action::Period(1)]) {
            page.put(x, 1, name, Style::Button, Some(action));
            x += name.len() as i32 + i32::from(width >= 5);
        }
    }
    fn fortnight_row(&self, page: &mut Page, geometry: Geometry, row: i32, y: i32) {
        let width = geometry.width / geometry.columns;
        for column in 0..geometry.columns {
            let week = row / 8 * geometry.columns + column;
            let offset = week * 7 - fortnight_day(self.selected);
            let x = column * width + if self.system() == CalendarSystem::Gregorian { (width - 15).max(0) / 2 } else { 0 };
            if row % 8 == 0 {
                // A week at chrono's lower bound may start before the first representable date.
                if let Some(date) = shift_days(self.selected, offset).or_else(|| shift_days(self.selected, offset + 6)) {
                    let title = date.format("Week %V, %G").to_string();
                    page.put(x, y, &title, Style::Heading, None);
                }
            } else if let Some(date) = shift_days(self.selected, offset + row % 8 - 1) {
                self.week_day(page, date, Point::new(x, y), width);
            }
        }
    }
    // A row of -1 draws the weekday headings for both full and mini months.
    fn grid_row(&self, page: &mut Page, first: NaiveDate, at: Point, width: i32, line: i32, grid: Grid) {
        let month_action = (self.view() == CalendarView::Year).then(|| Action::OpenMonth(first.month()));
        let compact = width < MINI_WIDTH;
        let row = line.div_euclid(grid.lines());
        for (column, heading) in WEEKDAYS.iter().enumerate() {
            let column = column as i32;
            let x = if compact {
                // Keep the first and last date at the edges, distributing spare cells between dates.
                at.x + (column * (width - 2) + 3) / 6
            } else if grid == Grid::Paired {
                at.x + (column * (width - 5) + 3) / 6
            } else {
                let start = column * width / 7;
                let end = (column + 1) * width / 7;
                at.x + start + (end - start - 2) / 2
            };
            if row < 0 {
                if grid == Grid::Paired { page.put(x + 1, at.y, heading, Style::Heading, month_action); }
                else if compact { page.put(x + 1, at.y, &heading[..1], Style::Heading, month_action); }
                else { page.put(x, at.y, heading, Style::Heading, month_action); }
            }
            else {
                let day = row * 7 + column - weekday(first) + 1;
                if let Ok(day) = u32::try_from(day) && let Some(date) = first.with_day(day) {
                    let style = if compact && column % 2 == 1 && date != self.today && date != self.selected { Style::Muted }
                        else { self.mark(date) };
                    self.day_cell(page, Point::new(x, at.y), date, style, grid.part(line));
                }
            }
        }
    }
    fn year_row(&self, page: &mut Page, geometry: Geometry, row: i32, y: i32) {
        let pitch = geometry.month_pitch();
        let line = row % pitch;
        for column in 0..geometry.columns {
            let month = (row / pitch * geometry.columns + column + 1) as u32;
            let Some(first) = month_start(self.selected).with_month(month) else { break; };
            let stride = geometry.grid.mini_width() + 1;
            let margin = if self.system() != CalendarSystem::Gregorian { (geometry.width + 1 - geometry.columns * stride).max(0) / 2 } else { 0 };
            let x = margin + column * stride;
            match line {
                0 => {
                    let mark = Style::Mark { selected: month == self.selected.month(), today: first.year() == self.today.year() && month == self.today.month() };
                    self.month_label(page, Point::new(x, y), first, mark, geometry.month_list);
                }
                _ if line < pitch - 1 => self.grid_row(page, first, Point::new(x, y), geometry.grid.mini_width(), line - 2, geometry.grid),
                _ => (),
            }
        }
    }
    fn decade_row(&self, page: &mut Page, geometry: Geometry, row: i32, y: i32) {
        let pitch = geometry.year_pitch();
        if row % pitch == 2 { return; }
        let width = (geometry.width / geometry.columns).min(12);
        let left = (geometry.width - geometry.columns * width) / 2;
        for column in 0..geometry.columns {
            let index = row / pitch * geometry.columns + column;
            if index >= 10 { break; }
            let year = decade_start(self.selected) + index;
            let Some(last) = NaiveDate::from_ymd_opt(year, 12, 31) else { continue; };
            let date = shift_months(self.selected, (year - self.selected.year()) * 12);
            let reading = date.and_then(|date| self.almanac.get(self.system(), date));
            let (label, style) = if row % pitch == 0 {
                let primary = match date {
                    Some(date) if width >= 11 && reading.is_some() => date.to_string(),
                    _ => format!("{year:04}"),
                };
                (primary, Style::Mark { selected: year == self.selected.year(), today: year == self.today.year() })
            } else {
                match reading {
                    Some(value) => (systems::short(value), Style::Button),
                    None => (format!("{} days", last.ordinal()), Style::Muted),
                }
            };
            let x = left + column * width + (width - label.len() as i32).max(0) / 2;
            page.put(x, y, &label, style, Some(Action::OpenYear(year)));
        }
    }
    fn input(&mut self, key: Key) -> EventProcessStatus {
        if key.modifier != KeyModifier::None { return EventProcessStatus::Ignored; }
        let action = match key.code {
            KeyCode::D => Action::View(CalendarView::Day), KeyCode::W => Action::View(CalendarView::Week),
            KeyCode::M => Action::View(CalendarView::Month), KeyCode::Y => Action::View(CalendarView::Year),
            KeyCode::F => Action::View(CalendarView::Fortnight), KeyCode::Q => Action::View(CalendarView::Quarter),
            KeyCode::X => Action::View(CalendarView::Decade),
            KeyCode::G => Action::System(CalendarSystem::Gregorian),
            KeyCode::L => Action::System(CalendarSystem::Vietnamese),
            KeyCode::C => Action::System(CalendarSystem::Chinese),
            KeyCode::J => Action::System(CalendarSystem::Japanese),
            KeyCode::H => Action::System(CalendarSystem::Hijri),
            KeyCode::B => Action::System(CalendarSystem::Hebrew),
            KeyCode::P => Action::System(CalendarSystem::MoonPhases),
            KeyCode::S => {
                let index = SYSTEMS.iter().position(|&system| system == self.system()).expect("all calendar systems are listed");
                Action::System(SYSTEMS[(index + 1) % SYSTEMS.len()])
            }
            KeyCode::V => {
                let index = VIEWS.iter().position(|&view| view == self.view()).expect("all calendar views are listed");
                Action::View(VIEWS[(index + 1) % VIEWS.len()])
            }
            KeyCode::T => Action::Today,
            KeyCode::PageUp => Action::Period(-1), KeyCode::PageDown => Action::Period(1),
            KeyCode::Enter if self.view() == CalendarView::Decade => Action::OpenYear(self.selected.year()),
            KeyCode::Enter if matches!(self.view(), CalendarView::Quarter | CalendarView::Year) => Action::OpenMonth(self.selected.month()),
            KeyCode::Enter if matches!(self.view(), CalendarView::Week | CalendarView::Fortnight | CalendarView::Month) => Action::OpenDay(self.selected),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => {
                let step = if matches!(key.code, KeyCode::Left | KeyCode::Up) { -1 } else { 1 };
                let horizontal = matches!(key.code, KeyCode::Left | KeyCode::Right);
                let date = match self.view() {
                    CalendarView::Fortnight => shift_days(self.selected, if horizontal { step * 7 } else { step }),
                    CalendarView::Quarter | CalendarView::Year | CalendarView::Decade => {
                        let columns = self.geometry().columns;
                        let months = if self.view() == CalendarView::Decade { 12 } else { 1 };
                        shift_months(self.selected, step * months * if horizontal { 1 } else { columns })
                    }
                    _ if horizontal => shift_days(self.selected, step),
                    CalendarView::Month => shift_days(self.selected, step * 7),
                    _ => return EventProcessStatus::Ignored,
                };
                self.select(date);
                self.rebuild(true);
                return EventProcessStatus::Processed;
            }
            _ => return EventProcessStatus::Ignored,
        };
        self.act(action);
        EventProcessStatus::Processed
    }
}
impl OnResize for CalendarControl {
    fn on_resize(&mut self, _: Size, size: Size) { self.size = size; self.rebuild(true); }
}
impl OnPaint for CalendarControl {
    fn on_paint(&self, surface: &mut Surface, theme: &Theme) {
        if self.page.width == 0 || self.page.height == 0 { return; }
        surface.fill_rect(Rect::new(0, 0, self.page.width - 1, self.page.height - 1), Character::with_attributes(' ', theme.window.normal));
        for label in &self.page.labels { surface.write_string(label.x, label.y, &label.text, label.style.attribute(theme), false); }
    }
}
impl OnKeyPressed for CalendarControl {
    fn on_key_pressed(&mut self, key: Key, _: char) -> EventProcessStatus {
        if !self.has_focus() { return EventProcessStatus::Ignored; }
        self.input(key)
    }
}
impl OnMouseEvent for CalendarControl {
    fn on_mouse_event(&mut self, event: &MouseEvent) -> EventProcessStatus {
        match event {
            MouseEvent::Pressed(data) if data.button == MouseButton::Left => {
                self.request_focus();
                let Some(action) = self.page.action_at(data.x, data.y) else { return EventProcessStatus::Ignored; };
                self.act(action);
            }
            MouseEvent::Wheel(direction) => {
                let step = if matches!(self.view(), CalendarView::Month | CalendarView::Quarter) { self.geometry().grid.lines() } else { 1 };
                match direction {
                    MouseWheelDirection::Up => self.scroll -= step,
                    MouseWheelDirection::Down => self.scroll += step,
                    _ => return EventProcessStatus::Ignored,
                }
                self.rebuild(false);
            }
            _ => return EventProcessStatus::Ignored,
        }
        EventProcessStatus::Processed
    }
}

#[Window(events = WindowEvents)]
pub(crate) struct CalendarWindow { calendar: Handle<CalendarControl>, closing: bool }
impl CalendarWindow {
    pub(crate) fn new(choices: Rc<TimeChoices>, today: NaiveDate) -> Self {
        let mut window = Self { base: Window::new("Calendar", layout!("a:c,w:48,h:16"), window::Flags::Sizeable),
            calendar: Handle::None, closing: false };
        window.calendar = window.add(CalendarControl::new(choices, today));
        window.base.request_focus_for_control(window.calendar);
        window
    }
    pub(crate) fn refresh(&mut self, today: NaiveDate) -> bool {
        let handle = self.calendar;
        self.control_mut(handle).is_some_and(|calendar| calendar.refresh(today))
    }
    pub(crate) fn is_closing(&self) -> bool { self.closing }
    pub(crate) fn shutdown(&mut self) { self.closing = true; self.close(); }
}
impl WindowEvents for CalendarWindow {
    fn on_cancel(&mut self) -> ActionRequest { self.closing = true; ActionRequest::Allow }
}

#[cfg(test)]
mod tests;
