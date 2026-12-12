use super::*;
use CalendarSystem::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate { NaiveDate::from_ymd_opt(year, month, day).unwrap() }

#[test]
fn new_year_follows_the_local_new_moon_in_each_zone() {
    let dates = Almanac::default();
    for (year, day, system) in [(2007, 17, Vietnamese), (2007, 18, Chinese), (2007, 18, Japanese),
        (2026, 17, Vietnamese), (2027, 6, Chinese), (2027, 7, Japanese)] {
        let first = date(year, 2, day);
        assert_eq!(dates.get(system, first), Some(Reading::Lunar { year, month: 1, day: 1, leap: false }), "{system:?} on {first}");
        assert!(matches!(dates.get(system, first.pred_opt().unwrap()),
            Some(Reading::Lunar { year: previous, month: 12, day: 29 | 30, .. }) if previous == year - 1));
    }
    assert_eq!(dates.get(Vietnamese, date(1985, 1, 21)), Some(Reading::Lunar { year: 1985, month: 1, day: 1, leap: false }));
    assert_eq!(dates.get(Chinese, date(1985, 2, 20)), Some(Reading::Lunar { year: 1985, month: 1, day: 1, leap: false }));
}

#[test]
fn leap_months_repeat_the_preceding_number_including_the_2033_solstice() {
    let dates = Almanac::default();
    for (system, first, month) in [(Vietnamese, date(2023, 3, 22), 2), (Chinese, date(2025, 7, 25), 6),
        (Japanese, date(2033, 12, 22), 11), (Chinese, date(2033, 12, 22), 11)] {
        assert_eq!(dates.get(system, first), Some(Reading::Lunar { year: first.year(), month, day: 1, leap: true }), "{system:?} on {first}");
        assert!(matches!(dates.get(system, first.pred_opt().unwrap()),
            Some(Reading::Lunar { month: previous, day: 29 | 30, leap: false, .. }) if previous == month));
    }
    assert_eq!(dates.get(Chinese, date(2025, 8, 23)), Some(Reading::Lunar { year: 2025, month: 7, day: 1, leap: false }));
}

#[test]
fn hebrew_civil_dates_distinguish_both_adars_and_roll_over_on_tishrei() {
    let dates = Almanac::default();
    for (gregorian, year, month, day, name) in [
        (date(2024, 2, 10), 5784, 6, 1, "Adar I"),
        (date(2024, 3, 24), 5784, 7, 14, "Adar II"),
        (date(2024, 4, 23), 5784, 8, 15, "Nisan"),
        (date(2024, 10, 2), 5784, 13, 29, "Elul"),
        (date(2024, 10, 3), 5785, 1, 1, "Tishrei"),
        (date(2025, 3, 14), 5785, 6, 14, "Adar"),
    ] {
        assert_eq!(dates.get(Hebrew, gregorian), Some(Reading::Named { year, month, day, name }));
    }
}

#[test]
fn civil_hijri_handles_the_friday_epoch_and_all_month_boundaries_in_a_full_cycle() {
    let dates = Almanac::default();
    assert_eq!(dates.get(Hijri, date(622, 7, 18)), None);
    assert_eq!(dates.get(Hijri, date(622, 7, 19)), Some(Reading::Named { year: 1, month: 1, day: 1, name: "Muharram" }));
    assert_eq!(dates.get(Hijri, date(2024, 3, 11)), Some(Reading::Named { year: 1445, month: 9, day: 1, name: "Ramadan" }));
    assert_eq!(dates.get(Hijri, date(2024, 7, 7)), Some(Reading::Named { year: 1445, month: 12, day: 30, name: "Dhu al-Hijjah" }));
    assert_eq!(dates.get(Hijri, date(2024, 7, 8)), Some(Reading::Named { year: 1446, month: 1, day: 1, name: "Muharram" }));
    for year in 1440..1470 {
        for month in 1..=12 {
            let first = fixed_from_tabular_islamic(year, month, 1, ISLAMIC_EPOCH_FRIDAY);
            assert!(matches!(hijri(first), Reading::Named { year: y, month: m, day: 1, .. } if (year, month) == (y, m)));
            assert!(matches!(hijri(first - 1), Reading::Named { day: 29 | 30, .. }));
        }
    }
}

#[test]
fn moon_events_use_the_whole_vietnamese_day_including_the_evening() {
    // April 2024. The new, first quarter and full events all cross a date boundary from UT.
    let dates = Almanac::default();
    for (day, phase) in [(2, Phase::LastQuarter), (8, Phase::WaningCrescent), (9, Phase::New),
        (10, Phase::WaxingCrescent), (16, Phase::FirstQuarter), (23, Phase::WaxingGibbous),
        (24, Phase::Full), (25, Phase::WaningGibbous)] {
        assert_eq!(dates.get(MoonPhases, date(2024, 4, day)), Some(Reading::Moon(phase)), "April {day}");
    }
    assert_eq!(dates.get(MoonPhases, date(2025, 5, 12)), Some(Reading::Moon(Phase::Full)), "23:56 local");
    for date in [date(1967, 7, 7), date(2054, 5, 7)] {
        assert!(matches!(dates.get(Vietnamese, date), Some(Reading::Lunar { day: 1, .. })));
        assert_eq!(dates.get(MoonPhases, date), Some(Reading::Moon(Phase::New)));
        assert_eq!(dates.get(MoonPhases, date.succ_opt().unwrap()), Some(Reading::Moon(Phase::WaxingCrescent)));
    }
}

#[test]
fn unsupported_dates_do_not_wrap_or_invoke_very_distant_astronomy() {
    let dates = Almanac::default();
    for system in [Gregorian, Vietnamese, Chinese, Japanese, Hebrew, Hijri, MoonPhases] {
        for date in [NaiveDate::MIN, NaiveDate::MAX] { assert_eq!(dates.get(system, date), None); }
    }
    for system in [Vietnamese, Chinese, Japanese, MoonPhases] {
        assert_eq!(dates.get(system, date(1900, 12, 31)), None);
        assert!(dates.get(system, date(1901, 1, 1)).is_some());
        assert!(dates.get(system, date(2100, 12, 31)).is_some());
        assert_eq!(dates.get(system, date(2101, 1, 1)), None);
    }
}

#[test]
fn every_lunar_month_in_the_supported_range_has_a_continuous_number_and_length() {
    let dates = Almanac::default();
    for system in [Vietnamese, Chinese, Japanese] {
        let mut previous = None;
        for date in date(1901, 1, 1).iter_days().take_while(|date| date.year() <= 2100) {
            let Some(Reading::Lunar { year, month, day, leap }) = dates.get(system, date) else {
                panic!("missing {system:?} date for {date}");
            };
            assert!((1..=12).contains(&month) && (1..=30).contains(&day), "{system:?} {date}");
            if let Some((y, m, d, was_leap)) = previous {
                if day > 1 {
                    assert_eq!((year, month, day - 1, leap), (y, m, d, was_leap), "{system:?} {date}");
                } else {
                    assert!(matches!(d, 29 | 30), "{system:?} {date}");
                    if leap {
                        assert_eq!((y, m, was_leap), (year, month, false), "{system:?} {date}");
                    } else if month == 1 {
                        assert_eq!((y, m), (year - 1, 12), "{system:?} {date}");
                    } else {
                        assert_eq!((y, m), (year, month - 1), "{system:?} {date}");
                    }
                }
            }
            previous = Some((year, month, day, leap));
        }
    }
}
