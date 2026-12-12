//! Secondary readings for a Gregorian civil date, independent of the host time zone.
use crate::config::time_tools::CalendarSystem;
use calendrical_calculations::chinese_based::{self, ChineseBased, YearBounds};
use calendrical_calculations::hebrew_keviyah::YearInfo;
use calendrical_calculations::islamic::{ISLAMIC_EPOCH_FRIDAY, fixed_from_tabular_islamic};
use calendrical_calculations::rata_die::RataDie;
use chrono::{Datelike, Days, NaiveDate};
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase { New, WaxingCrescent, FirstQuarter, WaxingGibbous, Full, WaningGibbous, LastQuarter, WaningCrescent }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Lunar { year: i32, month: u8, day: u8, leap: bool },
    Named { year: i32, month: u8, day: u8, name: &'static str },
    Moon(Phase),
}

// Use the modern meridian for each calendar, including for earlier dates.
struct Meridian<const HOURS: u8>;
impl<const HOURS: u8> ChineseBased for Meridian<HOURS> {
    fn utc_offset(_: RataDie) -> f64 { f64::from(HOURS) / 24.0 }
    const EPOCH: RataDie = chinese_based::Chinese::EPOCH;
    const DEBUG_NAME: &'static str = "fixed zone lunisolar";
}

struct LunarYear {
    hours: u8,
    bounds: YearBounds,
    year: i32,
    long_months: [bool; 13],
    leap_index: Option<u8>,
}
impl LunarYear {
    fn containing<const HOURS: u8>(date: RataDie) -> Self {
        let bounds = YearBounds::compute::<Meridian<HOURS>>(date);
        let (long_months, leap_index) = chinese_based::month_structure_for_year::<Meridian<HOURS>>(bounds.new_year, bounds.next_new_year);
        let year = calendrical_calculations::gregorian::year_from_fixed(bounds.new_year)
            .expect("the lunar new year is within the supported Gregorian range");
        Self { hours: HOURS, bounds, year, long_months, leap_index }
    }
    fn reading(&self, date: RataDie) -> Option<Reading> {
        let mut offset = date - self.bounds.new_year;
        for (index, &long) in self.long_months.iter().enumerate() {
            let days = if long { 30 } else { 29 };
            if offset < days {
                // Ordinals include the extra month. Its displayed number repeats the preceding month.
                let ordinal = index as u8 + 1;
                let month = ordinal - u8::from(self.leap_index.is_some_and(|leap| ordinal >= leap));
                return Some(Reading::Lunar { year: self.year, month, day: offset as u8 + 1, leap: self.leap_index == Some(ordinal) });
            }
            offset -= days;
        }
        None
    }
}

/// A window keeps a small cache so repainting a grid doesn't repeat the
/// astronomical search for every day. No data is fetched or saved to disk.
#[derive(Default)]
pub(crate) struct Almanac { years: RefCell<Vec<LunarYear>> }
impl Almanac {
    fn lunar<const HOURS: u8>(&self, date: RataDie) -> Option<Reading> {
        let mut years = self.years.borrow_mut();
        if let Some(year) = years.iter().find(|y| y.hours == HOURS && (y.bounds.new_year..y.bounds.next_new_year).contains(&date)) {
            return year.reading(date);
        }
        let year = LunarYear::containing::<HOURS>(date);
        let reading = year.reading(date);
        if years.len() >= 12 { years.remove(0); }
        years.push(year);
        reading
    }

    /// Returns no annotation for Gregorian alone or outside the supported range.
    pub(crate) fn get(&self, system: CalendarSystem, date: NaiveDate) -> Option<Reading> {
        let fixed = RataDie::new(i64::from(date.num_days_from_ce()));
        match system {
            CalendarSystem::Gregorian => None,
            CalendarSystem::Hebrew => (1..=9999).contains(&date.year()).then(|| hebrew(fixed)),
            CalendarSystem::Hijri => (fixed >= ISLAMIC_EPOCH_FRIDAY && date.year() <= 9999).then(|| hijri(fixed)),
            _ if !(1901..=2100).contains(&date.year()) => None,
            CalendarSystem::Vietnamese => self.lunar::<7>(fixed),
            CalendarSystem::Chinese => self.lunar::<8>(fixed),
            CalendarSystem::Japanese => self.lunar::<9>(fixed),
            CalendarSystem::MoonPhases => {
                // Both readings use UTC+7. Share the new moon boundary even
                // when two astronomical estimates straddle local midnight.
                let Reading::Lunar { day, .. } = self.lunar::<7>(fixed)? else { return None; };
                Some(Reading::Moon(phase(date, day)))
            }
        }
    }
}

fn hebrew(date: RataDie) -> Reading {
    const MONTHS: [&str; 12] = ["Tishrei", "Cheshvan", "Kislev", "Tevet", "Shevat", "Adar",
        "Nisan", "Iyar", "Sivan", "Tammuz", "Av", "Elul"];
    let (info, year) = YearInfo::year_containing_rd(date);
    let (month, day) = info.keviyah.month_day_for((date - info.new_year() + 1) as u16);
    let name = match (info.keviyah.is_leap(), month) {
        (true, 6) => "Adar I",
        (true, 7) => "Adar II",
        (true, 8..) => MONTHS[usize::from(month - 2)],
        _ => MONTHS[usize::from(month - 1)],
    };
    Reading::Named { year, month, day, name }
}

fn hijri(date: RataDie) -> Reading {
    const MONTHS: [&str; 12] = ["Muharram", "Safar", "Rabi I", "Rabi II", "Jumada I", "Jumada II",
        "Rajab", "Shaban", "Ramadan", "Shawwal", "Dhu al-Qadah", "Dhu al-Hijjah"];
    // Exact inverse of the civil 30-year cycle (Calendrical Calculations, ch. 8).
    // A mean-year estimate can place 1 Muharram in the preceding year.
    let year = ((30 * (date - ISLAMIC_EPOCH_FRIDAY) + 10646) / 10631) as i32;
    let offset = date - fixed_from_tabular_islamic(year, 1, 1, ISLAMIC_EPOCH_FRIDAY);
    let month = ((2 * offset / 59) + 1).min(12) as u8;
    let day = (date - fixed_from_tabular_islamic(year, month, 1, ISLAMIC_EPOCH_FRIDAY) + 1) as u8;
    Reading::Named { year, month, day, name: MONTHS[usize::from(month - 1)] }
}

fn phase(date: NaiveDate, lunar_day: u8) -> Phase {
    use astro::{lunar, time};
    if lunar_day == 1 { return Phase::New; }
    let first = date - Days::new(u64::from(lunar_day - 1));
    // astro truncates the lunation index toward zero relative to January
    // 2000. For negative indices, seed it half a cycle earlier so it selects
    // the lunation beginning on 'first' instead of the following one.
    let seed = if first.year() < 2000 { first - Days::new(14) } else { first };
    let lunation = time::Date { year: seed.year() as i16, month: seed.month() as u8,
        decimal_day: f64::from(seed.day()), cal_type: time::CalType::Gregorian };
    // Convert UTC+7 civil midnight to the same ephemeris time scale as the
    // phase instants. An event anywhere in the day takes precedence.
    let midnight = f64::from(date.num_days_from_ce()) + 1721424.5 - 7.0 / 24.0;
    let start = time::julian_ephemeris_day(midnight, time::delta_t(date.year(), date.month() as u8));
    let mut current = Phase::WaxingCrescent;
    for (kind, event, after) in [
        (lunar::Phase::First, Phase::FirstQuarter, Phase::WaxingGibbous),
        (lunar::Phase::Full, Phase::Full, Phase::WaningGibbous),
        (lunar::Phase::Last, Phase::LastQuarter, Phase::WaningCrescent),
    ] {
        let instant = lunar::time_of_phase(&lunation, &kind);
        if instant >= start + 1.0 { break; }
        if instant >= start { return event; }
        current = after;
    }
    current
}

#[cfg(test)]
mod tests;
