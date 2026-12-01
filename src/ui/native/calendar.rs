use crate::config::time_tools::{CalendarView, TimeChoices};
use appcui::prelude::*;
use chrono::{Datelike, Months, NaiveDate, TimeDelta};
use std::rc::Rc;

const VIEWS: [CalendarView; 4] = [CalendarView::Day, CalendarView::Week, CalendarView::Month, CalendarView::Year];
const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MINI_WIDTH: i32 = 21;
const MINI_HEIGHT: i32 = 8;

fn shift_months(date: NaiveDate, months: i32) -> Option<NaiveDate> {
    let count = Months::new(months.unsigned_abs());
    if months < 0 { date.checked_sub_months(count) } else { date.checked_add_months(count) }
}

fn shift_days(date: NaiveDate, days: i32) -> Option<NaiveDate> {
    date.checked_add_signed(TimeDelta::days(i64::from(days)))
}

fn weekday(date: NaiveDate) -> i32 { date.weekday().num_days_from_monday() as i32 }

fn month_start(date: NaiveDate) -> NaiveDate { date.with_day(1).expect("every month has a first day") }

fn month_row(date: NaiveDate) -> i32 { (weekday(month_start(date)) + date.day0() as i32) / 7 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { View(CalendarView), Period(i32), Today, OpenDay(NaiveDate), OpenMonth(u32) }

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
struct Geometry { width: i32, height: i32, title_y: i32, body_y: i32, columns: i32, month_list: bool }
impl Geometry {
    fn new(size: Size, view: CalendarView) -> Self {
        let width = size.width.min(u16::MAX.into()) as i32;
        let height = size.height.min(u16::MAX.into()) as i32;
        let title_y = if width >= 46 { 1 } else { 2 };
        let body_y = title_y + if view == CalendarView::Month { 2 } else { 1 };
        let columns = ((width + 1) / (MINI_WIDTH + 1)).clamp(1, 12);
        Self { width, height, title_y, body_y, columns, month_list: width < MINI_WIDTH }
    }
    fn visible_rows(self) -> i32 { (self.height - self.body_y).max(0) }
    fn month_pitch(self) -> i32 { if self.month_list { 1 } else { MINI_HEIGHT + 1 } }
    fn month_top(self, month0: u32) -> i32 { month0 as i32 / self.columns * self.month_pitch() }
    fn year_rows(self) -> i32 { self.month_top(11) + if self.month_list { 1 } else { MINI_HEIGHT } }
}

#[CustomControl(overwrite = OnPaint+OnKeyPressed+OnMouseEvent+OnResize)]
struct CalendarControl {
    choices: Rc<TimeChoices>, today: NaiveDate, selected: NaiveDate, following_today: bool,
    size: Size, scroll: i32, page: Page,
}
impl CalendarControl {
    fn new(choices: Rc<TimeChoices>, today: NaiveDate) -> Self {
        Self { base: ControlBase::new(Layout::fill(), true), choices, today, selected: today, following_today: true,
            size: Size::default(), scroll: 0, page: Page::default() }
    }
    fn view(&self) -> CalendarView { self.choices.get().view }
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
            Action::Today => self.select(Some(self.today)),
            Action::OpenDay(date) => { self.select(Some(date)); self.set_view(CalendarView::Day); }
            Action::OpenMonth(month) => {
                self.select(shift_months(self.selected, month as i32 - self.selected.month() as i32));
                self.set_view(CalendarView::Month);
            }
            Action::Period(step) => self.select(match self.view() {
                CalendarView::Day => shift_days(self.selected, step),
                CalendarView::Week => shift_days(self.selected, step * 7),
                CalendarView::Month => shift_months(self.selected, step),
                CalendarView::Year => shift_months(self.selected, step * 12),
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
            CalendarView::Day => 3,
            CalendarView::Week => 7,
            CalendarView::Month => {
                let last = (28..=31).rev().find_map(|day| self.selected.with_day(day)).expect("every month has 28 days");
                month_row(last) + 1
            }
            CalendarView::Year => geometry.year_rows(),
        }
    }
    fn selected_rows(&self, geometry: Geometry) -> (i32, i32) {
        let first = match self.view() {
            CalendarView::Day => 0,
            CalendarView::Week => weekday(self.selected),
            CalendarView::Month => month_row(self.selected),
            CalendarView::Year => geometry.month_top(self.selected.month0()),
        };
        let last = if self.view() == CalendarView::Year && !geometry.month_list { first + MINI_HEIGHT - 1 } else { first };
        (first, last)
    }
    fn rebuild(&mut self, reveal: bool) {
        let geometry = Geometry::new(self.size, self.view());
        let rows = self.rows(geometry);
        let visible = geometry.visible_rows();
        if reveal && visible > 0 {
            let (first, last) = self.selected_rows(geometry);
            self.scroll = self.scroll.clamp((last + 1 - visible).min(first), first);
        }
        self.scroll = self.scroll.clamp(0, (rows - visible).max(0));
        let mut page = Page { width: geometry.width, height: geometry.height, labels: Vec::new() };
        self.toolbar(&mut page, geometry);
        let title = match self.view() {
            CalendarView::Day => self.selected.format("%A").to_string(),
            CalendarView::Week => format!("ISO week {:02}, {}", self.selected.iso_week().week(), self.selected.iso_week().year()),
            CalendarView::Month => self.selected.format("%B %Y").to_string(),
            CalendarView::Year => self.selected.year().to_string(),
        };
        page.put(0, geometry.title_y, &title, Style::Heading, None);
        let grid_width = geometry.width.clamp(14, 35);
        // When even two cells per weekday cannot fit, keep the selected column visible.
        let left = if geometry.width < 14 { (geometry.width - (weekday(self.selected) + 1) * 2).min(0) }
            else { (geometry.width - grid_width) / 2 };
        if self.view() == CalendarView::Month {
            self.grid_row(&mut page, month_start(self.selected), Point::new(left, geometry.body_y - 1), grid_width, -1);
        }
        for row in self.scroll..(self.scroll + visible).min(rows) {
            let y = geometry.body_y + row - self.scroll;
            match self.view() {
                CalendarView::Day => {
                    let label = match row {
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
                    page.put(0, y, &date.format("%a %d %b %Y").to_string(), self.mark(date), Some(Action::OpenDay(date)));
                },
                CalendarView::Month => self.grid_row(&mut page, month_start(self.selected), Point::new(left, y), grid_width, row),
                CalendarView::Year => self.year_row(&mut page, geometry, row, y),
            }
        }
        self.page = page;
    }
    fn mark(&self, date: NaiveDate) -> Style { Style::Mark { selected: date == self.selected, today: date == self.today } }
    fn toolbar(&self, page: &mut Page, geometry: Geometry) {
        let width = geometry.width;
        let mut x = 0;
        if width >= 17 {
            page.put(0, 0, "View", Style::Heading, None);
            x = 5;
        }
        let names = if width >= 25 { ["Day", "Week", "Month", "Year"] }
            else if width >= 17 { ["Day", "Wk", "Mo", "Yr"] } else { ["D", "W", "M", "Y"] };
        for (name, view) in names.into_iter().zip(VIEWS) {
            let style = if view == self.view() { Style::Mark { selected: true, today: false } } else { Style::Button };
            page.put(x, 0, name, style, Some(Action::View(view)));
            x += name.len() as i32 + 1;
        }
        let y = if geometry.title_y == 1 { x += 1; 0 } else { x = 0; 1 };
        let names = if width >= 20 { ["Previous", "Today", "Next"] } else { ["<", "Today", ">"] };
        for (name, action) in names.into_iter().zip([Action::Period(-1), Action::Today, Action::Period(1)]) {
            page.put(x, y, name, Style::Button, Some(action));
            x += name.len() as i32 + 1;
        }
    }
    // A row of -1 draws the weekday headings for both full and mini months.
    fn grid_row(&self, page: &mut Page, first: NaiveDate, at: Point, width: i32, row: i32) {
        let month_action = (self.view() == CalendarView::Year).then(|| Action::OpenMonth(first.month()));
        let compact = width < MINI_WIDTH;
        for (column, heading) in WEEKDAYS.iter().enumerate() {
            let column = column as i32;
            let x = if compact {
                // Keep the first and last date at the edges, distributing spare cells between dates.
                at.x + (column * (width - 2) + 3) / 6
            } else {
                let start = column * width / 7;
                let end = (column + 1) * width / 7;
                at.x + start + (end - start - 2) / 2
            };
            if row < 0 {
                if compact { page.put(x + 1, at.y, &heading[..1], Style::Heading, month_action); }
                else { page.put(x, at.y, heading, Style::Heading, month_action); }
            }
            else {
                let day = row * 7 + column - weekday(first) + 1;
                if let Ok(day) = u32::try_from(day) && let Some(date) = first.with_day(day) {
                    let style = if compact && column % 2 == 1 && date != self.today && date != self.selected { Style::Muted }
                        else { self.mark(date) };
                    page.put(x, at.y, &format!("{:2}", date.day()), style, month_action.or(Some(Action::OpenDay(date))));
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
            let x = column * (MINI_WIDTH + 1);
            match line {
                0 => {
                    let mark = Style::Mark { selected: month == self.selected.month(), today: first.year() == self.today.year() && month == self.today.month() };
                    page.put(x, y, &first.format("%B").to_string(), mark, Some(Action::OpenMonth(month)));
                }
                1..=7 => self.grid_row(page, first, Point::new(x, y), MINI_WIDTH, line - 2),
                _ => (),
            }
        }
    }
    fn input(&mut self, key: Key) -> EventProcessStatus {
        if key.modifier != KeyModifier::None { return EventProcessStatus::Ignored; }
        let action = match key.code {
            KeyCode::D => Action::View(CalendarView::Day), KeyCode::W => Action::View(CalendarView::Week),
            KeyCode::M => Action::View(CalendarView::Month), KeyCode::Y => Action::View(CalendarView::Year),
            KeyCode::V => {
                let index = VIEWS.iter().position(|&view| view == self.view()).expect("all calendar views are listed");
                Action::View(VIEWS[(index + 1) % VIEWS.len()])
            }
            KeyCode::T => Action::Today,
            KeyCode::PageUp => Action::Period(-1), KeyCode::PageDown => Action::Period(1),
            KeyCode::Enter if self.view() == CalendarView::Year => Action::OpenMonth(self.selected.month()),
            KeyCode::Enter if matches!(self.view(), CalendarView::Week | CalendarView::Month) => Action::OpenDay(self.selected),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => {
                let step = if matches!(key.code, KeyCode::Left | KeyCode::Up) { -1 } else { 1 };
                let horizontal = matches!(key.code, KeyCode::Left | KeyCode::Right);
                let date = match self.view() {
                    CalendarView::Year => {
                        let columns = Geometry::new(self.size, self.view()).columns;
                        shift_months(self.selected, if horizontal { step } else { step * columns })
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
            MouseEvent::Wheel(MouseWheelDirection::Up) => { self.scroll -= 1; self.rebuild(false); }
            MouseEvent::Wheel(MouseWheelDirection::Down) => { self.scroll += 1; self.rebuild(false); }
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
