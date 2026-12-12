use super::{Action, CalendarControl, CalendarSystem, CalendarView, Geometry, MINI_WIDTH, Page, Style, quarter, shift_months};
use crate::runtime::calendar::{Phase, Reading};
use appcui::prelude::Point;
use chrono::{Datelike, NaiveDate};

pub(super) const SYSTEMS: [CalendarSystem; 7] = [
    CalendarSystem::Gregorian, CalendarSystem::Vietnamese, CalendarSystem::Chinese, CalendarSystem::Japanese,
    CalendarSystem::Hijri, CalendarSystem::Hebrew, CalendarSystem::MoonPhases,
];

// Seven pairs of two-digit days plus a separator and six gaps.
const PAIR_WIDTH: i32 = 7 * 6 - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Grid { Single, Paired, Stacked }
pub(super) enum Part { Primary, Both, Secondary }
impl Grid {
    pub(super) fn fit(secondary: bool, view: CalendarView, width: i32, rows: i32) -> Self {
        if !secondary || (view == CalendarView::Quarter && quarter::heading_rows(width) == 0) { return Self::Single; }
        // Two or three stacked mini months can fit beside one another when
        // a single wide month would leave half of the window empty.
        if view == CalendarView::Year && rows >= 14 && (2 * MINI_WIDTH + 1..2 * PAIR_WIDTH + 1).contains(&width) {
            return Self::Stacked;
        }
        let needed = if view == CalendarView::Quarter { 3 + 14 * 6 - 1 } else { PAIR_WIDTH };
        if width >= needed { Self::Paired } else if rows >= 2 { Self::Stacked } else { Self::Single }
    }
    pub(super) fn mini_width(self) -> i32 { if self == Self::Paired { PAIR_WIDTH } else { MINI_WIDTH } }
    pub(super) fn lines(self) -> i32 { if self == Self::Stacked { 2 } else { 1 } }
    pub(super) fn part(self, line: i32) -> Part {
        match self {
            Self::Paired => Part::Both,
            Self::Stacked if line % 2 == 1 => Part::Secondary,
            _ => Part::Primary,
        }
    }
}

fn phase_name(phase: Phase) -> (&'static str, &'static str) {
    match phase {
        Phase::New => ("NM", "New moon"),
        Phase::WaxingCrescent => ("C+", "Waxing crescent"),
        Phase::FirstQuarter => ("1Q", "First quarter"),
        Phase::WaxingGibbous => ("G+", "Waxing gibbous"),
        Phase::Full => ("FM", "Full moon"),
        Phase::WaningGibbous => ("G-", "Waning gibbous"),
        Phase::LastQuarter => ("3Q", "Last quarter"),
        Phase::WaningCrescent => ("C-", "Waning crescent"),
    }
}

// Make the starts of months and the four principal phases easy to scan.
fn milestone(value: Reading) -> bool {
    matches!(value, Reading::Lunar { day: 1, .. } | Reading::Named { day: 1, .. }
        | Reading::Moon(Phase::New | Phase::FirstQuarter | Phase::Full | Phase::LastQuarter))
}

fn full(value: Reading) -> String {
    match value {
        Reading::Lunar { year, month, day, leap } => format!("{day:02}/{month:02}/{year}{}", if leap { " leap" } else { "" }),
        Reading::Named { year, day, name, .. } => format!("{day} {name} {year}"),
        Reading::Moon(phase) => phase_name(phase).1.into(),
    }
}

pub(super) fn short(value: Reading) -> String {
    match value {
        Reading::Lunar { month, day, leap, .. } => format!("{day:02}/{month:02}{}", if leap { "L" } else { "" }),
        Reading::Named { month, day, .. } => format!("{day:02}/{month:02}"),
        Reading::Moon(phase) => phase_name(phase).0.into(),
    }
}

impl CalendarControl {
    pub(super) fn system_footer(&self, page: &mut Page, geometry: Geometry) {
        if geometry.footer == 0 { return; }
        if self.system() != CalendarSystem::Gregorian && self.view() != CalendarView::Day {
            self.reading_line(page, geometry.height - geometry.footer, true);
            if geometry.footer == 1 { return; }
        }
        let width = geometry.width;
        let names = match width {
            55.. => ["Gregorian", "Vietnamese", "Chinese", "Japanese", "Hijri", "Hebrew", "Moon"],
            36.. => ["Gregorian", "VN", "CN", "JP", "Hijri", "Hebrew", "Moon"],
            31.. => ["Greg", "VN", "CN", "JP", "Hijri", "Hebrew", "Moon"],
            26.. => ["Greg", "VN", "CN", "JP", "Hij", "Heb", "Moon"],
            18.. => ["G", "VN", "CN", "JP", "Hi", "He", "P"],
            _ => ["G", "L", "C", "J", "H", "B", "P"],
        };
        let letters = names.iter().map(|s| s.len() as i32).sum::<i32>();
        let gap = ((width - letters) / 6).clamp(0, 3);
        let mut x = ((width - letters - gap * 6) / 2).max(0);
        for (system, name) in SYSTEMS.into_iter().zip(names) {
            let style = if system == self.system() { Style::Mark { selected: true, today: false } } else { Style::Button };
            page.put(x, geometry.height - 1, name, style, Some(Action::System(system)));
            x += name.len() as i32 + gap;
        }
    }

    pub(super) fn reading_line(&self, page: &mut Page, y: i32, include_date: bool) {
        let (name, abbreviation, range) = match self.system() {
            CalendarSystem::Gregorian => return,
            CalendarSystem::Vietnamese => ("Vietnamese UTC+7", "VN", "1901-2100"),
            CalendarSystem::Chinese => ("Chinese UTC+8", "CN", "1901-2100"),
            CalendarSystem::Japanese => ("Japanese UTC+9", "JP", "1901-2100"),
            CalendarSystem::Hijri => ("Civil Hijri", "Hijri", "622-07-19 to 9999"),
            CalendarSystem::Hebrew => ("Hebrew", "Heb", "1-9999"),
            CalendarSystem::MoonPhases => ("Moon UTC+7", "Moon", "1901-2100"),
        };
        let reading = self.almanac.get(self.system(), self.selected);
        let value = reading.map(full).unwrap_or_else(|| format!("available {range}"));
        let prefix = if include_date { format!("{}  ", self.selected) } else { String::new() };
        let compact = if include_date { self.selected.format("%d/%m ").to_string() } else { String::new() };
        let brief = reading.map(short).unwrap_or_else(|| range.into());
        let local_name = name.split_once(" UTC").map_or(name, |(label, _)| label);
        let choices = [
            format!("{prefix}{name}  {value}"), format!("{prefix}{local_name}  {value}"), format!("{prefix}{abbreviation}  {value}"),
            format!("{compact}{abbreviation} {value}"), format!("{compact}{value}"),
            format!("{compact}{abbreviation} {brief}"), format!("{compact}{brief}"),
        ];
        let label = choices.iter().find(|s| s.len() <= page.width as usize).unwrap_or(&brief);
        let x = if include_date { (page.width - label.len() as i32).max(0) / 2 } else { 0 };
        page.put(x, y, label, Style::Heading, None);
    }

    pub(super) fn day_cell(&self, page: &mut Page, at: Point, date: NaiveDate, style: Style, part: Part) {
        let action = if self.view() == CalendarView::Year { Action::OpenMonth(date.month()) } else { Action::OpenDay(date) };
        if !matches!(part, Part::Secondary) {
            page.put(at.x, at.y, &format!("{:2}", date.day()), style, Some(action));
        }
        if matches!(part, Part::Primary) { return; }
        let Some(value) = self.almanac.get(self.system(), date) else { return; };
        let mut label = match value {
            Reading::Lunar { day, .. } | Reading::Named { day, .. } => format!("{day:02}"),
            Reading::Moon(phase) => phase_name(phase).0.into(),
        };
        let mut x = at.x;
        if matches!(part, Part::Both) {
            label.insert(0, '/');
            x += 2;
        }
        // The smallest grids can have adjacent two-digit values without any
        // gap. Keep the alternating columns distinct on both lines.
        let style = if date == self.selected || date == self.today { self.mark(date) }
            else if page.width < MINI_WIDTH {
                if style == Style::Muted { Style::Button } else { Style::Muted }
            }
            else if milestone(value) { Style::Button }
            else if style == Style::Muted { Style::Normal }
            else { Style::Muted };
        page.put(x, at.y, &label, style, Some(action));
    }

    pub(super) fn week_day(&self, page: &mut Page, date: NaiveDate, at: Point, width: i32) {
        let action = Some(Action::OpenDay(date));
        let Some(value) = self.almanac.get(self.system(), date) else {
            let format = if self.view() == CalendarView::Week || (width >= 15 && (0..=9999).contains(&date.year())) { "%a %d %b %Y" } else { "%a %d %b" };
            page.put(at.x, at.y, &date.format(format).to_string(), self.mark(date), action);
            return;
        };
        // Leave a gap between adjacent weeks in Fortnight.
        let space = width - i32::from(self.view() == CalendarView::Fortnight);
        let format = if space >= 23 { "%a %d %b %Y" } else if space >= 17 { "%a %d %b" }
            else if space >= 12 { "%d/%m" } else { "%d" };
        let label = date.format(format).to_string();
        let offset = label.len() as i32 + if space >= 23 { 2 } else { 1 };
        let detailed = full(value);
        let extra = if offset + detailed.len() as i32 <= space { detailed } else { short(value) };
        page.put(at.x, at.y, &label, self.mark(date), action);
        let style = if date == self.selected || date == self.today { self.mark(date) }
            else if milestone(value) { Style::Button } else { Style::Muted };
        page.put(at.x + offset, at.y, &extra, style, action);
    }

    pub(super) fn month_label(&self, page: &mut Page, at: Point, first: NaiveDate, style: Style, list: bool) {
        let mut label = first.format("%B").to_string();
        if list && let Some(date) = shift_months(self.selected, first.month() as i32 - self.selected.month() as i32)
            && let Some(reading) = self.almanac.get(self.system(), date) {
            label = format!("{}  {}", date.format("%d %b"), short(reading));
        }
        page.put(at.x, at.y, &label, style, Some(Action::OpenMonth(first.month())));
    }
}
