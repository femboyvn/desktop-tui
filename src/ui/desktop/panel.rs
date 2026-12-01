use crate::config::preferences::{DateFormat, PanelPreferences};
use crate::platform::linux::{NetworkStatus, StatusSnapshot};
use appcui::prelude::{appbar, AppBar, Handle};
use chrono::NaiveDateTime;
use std::ops::Range;

// Visual order, compact priority, full text, compact text.
type Reading = (usize, usize, String, String);
const CLOCK: usize = 1;
const DATE: usize = 2;

fn readings(
    settings: &PanelPreferences,
    status: &StatusSnapshot,
    now: NaiveDateTime,
    pending: bool,
) -> Vec<Reading> {
    // Order is visual order; priority controls which complete readings survive
    // when even the compact panel cannot fit.
    let mut parts = Vec::new();
    if pending {
        parts.push((0, 0, "System pending".into(), "Busy".into()));
    }
    if settings.enabled {
        if settings.show_clock {
            let text = now.format(settings.time_format()).to_string();
            parts.push((CLOCK, 1, text.clone(), text));
        }
        if settings.show_date {
            let format = match settings.date_format {
                DateFormat::Short => "%a %d %b",
                DateFormat::Iso => "%Y-%m-%d",
                DateFormat::DayMonth => "%d/%m",
            };
            parts.push((
                DATE,
                3,
                now.format(format).to_string(),
                now.format("%d/%m").to_string(),
            ));
        }
        if settings.show_network {
            let compact = match &status.network {
                NetworkStatus::Checking => "Net...".into(),
                NetworkStatus::Unavailable => "Net?".into(),
                NetworkStatus::Offline => "Offline".into(),
                NetworkStatus::Connected {
                    wireless: true,
                    signal,
                    ..
                } => signal.map_or_else(|| "WiFi".into(), |value| format!("W{value}%")),
                NetworkStatus::Connected { .. } => "Net".into(),
            };
            parts.push((
                3,
                2,
                network_caption(&status.network, settings.show_interface),
                compact,
            ));
        }
        if settings.show_battery {
            if let Some(battery) = &status.battery {
                let suffix = if battery.charging { "+" } else { "" };
                parts.push((
                    4,
                    4,
                    format!("Bat {}%{suffix}", battery.percent),
                    format!("B{}%{suffix}", battery.percent),
                ));
            }
        }
        for (order, enabled, label, short, value) in [
            (
                5,
                settings.show_cpu,
                "CPU",
                "C",
                status.resources.cpu_percent,
            ),
            (
                6,
                settings.show_ram,
                "RAM",
                "M",
                status.resources.ram.as_ref().map(|usage| usage.percent()),
            ),
            (
                7,
                settings.show_disk,
                "Disk",
                "D",
                status.resources.disk.as_ref().map(|usage| usage.percent()),
            ),
        ] {
            if enabled {
                let (full, compact) = value.map_or_else(
                    || (format!("{label} N/A"), format!("{short}?")),
                    |value| (format!("{label} {value}%"), format!("{short}{value}%")),
                );
                parts.push((order, order, full, compact));
            }
        }
        if settings.show_network_usage {
            let (full, compact) = status.resources.network.as_ref().map_or_else(
                || ("Net I/O N/A".into(), "v?^?".into()),
                |rate| {
                    (
                        format!(
                            "Rx {} Tx {}",
                            format_rate(rate.received_per_second, false),
                            format_rate(rate.transmitted_per_second, false)
                        ),
                        format!(
                            "v{}^{}",
                            format_rate(rate.received_per_second, true),
                            format_rate(rate.transmitted_per_second, true)
                        ),
                    )
                },
            );
            parts.push((8, 8, full, compact));
        }
    }
    parts
}

#[derive(Default)]
struct Caption {
    text: String,
    clock: Option<Range<usize>>,
    date: Option<Range<usize>>,
}

impl Caption {
    fn segments(&self) -> [&str; 5] {
        let clock = self.clock.clone().unwrap_or(0..0);
        let date = self.date.clone().unwrap_or(clock.end..clock.end);
        [
            &self.text[..clock.start], &self.text[clock.clone()],
            &self.text[clock.end..date.start], &self.text[date.clone()], &self.text[date.end..],
        ]
    }
}

/// Keep complete readings and record the exact cells owned by each button.
/// Text here is ASCII, including the sanitized interface name.
fn fit(parts: &[Reading], width: usize, prefix: &str) -> Caption {
    let available = width.saturating_sub(prefix.len() + 1);
    let full_width = parts.iter().map(|part| part.2.len()).sum::<usize>()
        + 3 * parts.len().saturating_sub(1);
    let mut selected = Vec::new();
    let separator = if full_width <= available {
        selected.extend(parts.iter().map(|part| (part.0, part.2.as_str())));
        " | "
    } else {
        let mut by_priority: Vec<_> = parts.iter().collect();
        by_priority.sort_by_key(|part| part.1);
        let mut used = 0;
        for (order, _, _, text) in by_priority {
            let length = text.len() + usize::from(!selected.is_empty());
            if used + length <= available {
                used += length;
                selected.push((*order, text.as_str()));
            }
        }
        selected.sort_by_key(|part| part.0);
        " "
    };

    let mut caption = Caption { text: prefix.to_owned(), ..Default::default() };
    for (index, (order, text)) in selected.iter().enumerate() {
        if index != 0 { caption.text.push_str(separator); }
        let start = caption.text.len();
        caption.text.push_str(text);
        match *order {
            CLOCK => caption.clock = Some(start..caption.text.len()),
            DATE => caption.date = Some(start..caption.text.len()),
            _ => {}
        }
    }
    if !selected.is_empty() { caption.text.push(' '); }
    caption
}

pub(super) struct PanelContent {
    caption: Caption,
    tooltip: String,
    pub grouped_apps: bool,
}

pub(super) fn content(
    settings: &PanelPreferences, status: &StatusSnapshot, now: NaiveDateTime, pending: bool,
    unread: usize, width: usize, app_widths: &[usize],
) -> PanelContent {
    let readings = readings(settings, status, now, pending);
    let activity = if unread > 0 { format!("Activity {unread}") } else { String::new() };
    let full: Vec<_> = std::iter::once(activity.as_str()).filter(|s| !s.is_empty())
        .chain(readings.iter().map(|part| part.2.as_str())).collect();
    let desired = full.iter().map(|s| s.len()).sum::<usize>()
        + 3 * full.len().saturating_sub(1) + usize::from(!full.is_empty());
    let layout = bar_layout(width, desired, app_widths);
    let mut prefix = String::new();
    if unread > 0 {
        prefix = format!("{activity} ");
        if prefix.len() > layout.status_width { prefix = format!("A{unread} "); }
        if prefix.len() > layout.status_width { prefix.clear(); }
    }
    PanelContent {
        caption: fit(&readings, layout.status_width, &prefix),
        tooltip: full.join("\n"),
        grouped_apps: layout.grouped_apps,
    }
}

#[derive(Default, Copy, Clone)]
pub(super) struct PanelItems {
    before: Handle<appbar::Label>,
    pub clock: Handle<appbar::Button>,
    between: Handle<appbar::Label>,
    pub date: Handle<appbar::Button>,
    after: Handle<appbar::Label>,
}

impl PanelItems {
    pub fn new(bar: &mut AppBar) -> Self {
        // AppCUI orders right-hand items from the edge inward and uses the
        // caption width exactly. Keep padding/separators in passive labels.
        let side = appbar::Side::Right;
        Self {
            before: bar.add(appbar::Label::new("", 4, side)),
            clock: bar.add(appbar::Button::new("", 3, side)),
            between: bar.add(appbar::Label::new("", 2, side)),
            date: bar.add(appbar::Button::new("", 1, side)),
            after: bar.add(appbar::Label::new("", 0, side)),
        }
    }

    pub fn request_layout(self, bar: &mut AppBar) {
        // Resize truncates AppCUI's shown list. Invalidate it even when the
        // panel is empty so the desktop can regroup or reveal app menus.
        if let Some(label) = bar.get_mut(self.after) {
            let caption = label.caption().to_owned();
            label.set_caption(&caption);
        }
    }

    pub fn update(self, bar: &mut AppBar, content: &PanelContent, show: bool) -> bool {
        let [before, clock, between, date, after] = content.caption.segments();
        let mut changed = false;
        for (handle, text) in [(self.before, before), (self.between, between), (self.after, after)] {
            if let Some(label) = bar.get_mut(handle) {
                if label.caption() != text { label.set_caption(text); changed = true; }
                label.set_tooltip(&content.tooltip);
            }
            if show && !text.is_empty() { bar.show(handle); }
        }
        for (handle, text) in [(self.clock, clock), (self.date, date)] {
            if let Some(button) = bar.get_mut(handle) {
                if button.caption() != text { button.set_caption(text); changed = true; }
                button.set_tooltip(&content.tooltip);
            }
            if show && !text.is_empty() { bar.show(handle); }
        }
        changed
    }
}

fn format_rate(bytes: u64, compact: bool) -> String {
    let units = [
        ("B/s", "B"),
        ("KiB/s", "K"),
        ("MiB/s", "M"),
        ("GiB/s", "G"),
        ("TiB/s", "T"),
        ("PiB/s", "P"),
    ];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    let number = if unit == 0 || value >= 10.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    if compact {
        format!("{number}{}", units[unit].1)
    } else {
        format!("{number} {}", units[unit].0)
    }
}

fn network_caption(status: &NetworkStatus, show_interface: bool) -> String {
    match status {
        NetworkStatus::Checking => "Net ...".to_owned(),
        NetworkStatus::Unavailable => "Net N/A".to_owned(),
        NetworkStatus::Offline => "Net offline".to_owned(),
        NetworkStatus::Connected {
            interface,
            wireless,
            signal,
        } => {
            let mut text = if *wireless {
                signal.map_or_else(
                    || "WiFi up".to_owned(),
                    |percent| format!("WiFi {percent}%"),
                )
            } else {
                "Net up".to_owned()
            };
            if show_interface {
                let interface: String = interface
                    .chars()
                    .filter(char::is_ascii_graphic)
                    .take(15)
                    .collect();
                if !interface.is_empty() {
                    text.push(' ');
                    text.push_str(&interface);
                }
            }
            text
        }
    }
}

struct BarLayout {
    pub status_width: usize,
    pub grouped_apps: bool,
}
fn bar_layout(width: usize, desired_status: usize, app_widths: &[usize]) -> BarLayout {
    // Desktop + Application + Tilling + separator = 32. AppCUI requires more than five
    // free columns even when every item is placed on the left.
    let available = width.saturating_sub(6);
    let grouped_apps = !app_widths.is_empty()
        && 32 + app_widths.iter().sum::<usize>() + desired_status > available;
    let menu_width = 32
        + if grouped_apps {
            6
        } else {
            app_widths.iter().sum::<usize>()
        };
    BarLayout {
        status_width: desired_status
            .min(128)
            .min(available.saturating_sub(menu_width)),
        grouped_apps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::linux::{BatteryStatus, NetworkStatus, StatusSnapshot};
    fn render(settings: &PanelPreferences, status: &StatusSnapshot, now: NaiveDateTime, width: usize, pending: bool) -> String {
        fit(&readings(settings, status, now, pending), width, "").text
    }
    fn now() -> chrono::NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 10, 27)
            .unwrap()
            .and_hms_opt(14, 5, 9)
            .unwrap()
    }

    #[test]
    fn time_and_date_hit_targets_follow_visible_readings_and_share_full_tooltip() {
        let mut settings = PanelPreferences {
            show_battery: false, show_cpu: false, show_ram: false, show_disk: false,
            show_network_usage: false, ..Default::default()
        };
        let status = StatusSnapshot { network: NetworkStatus::Offline, ..Default::default() };
        let wide = content(&settings, &status, now(), true, 3, 150, &[]);
        assert_eq!(wide.caption.segments(),
            ["Activity 3 System pending | ", "14:05", " | ", "Tue 27 Oct", " | Net offline "]);
        assert_eq!(wide.tooltip, "Activity 3\nSystem pending\n14:05\nTue 27 Oct\nNet offline");

        // At 55 columns the clock and connection outrank the date.
        let narrow = content(&settings, &status, now(), false, 0, 55, &[]);
        assert_eq!(narrow.caption.segments(), ["", "14:05", "", "", " Offline "]);
        assert_eq!(narrow.tooltip, "14:05\nTue 27 Oct\nNet offline");
        settings.show_clock = false;
        let date = content(&settings, &status, now(), false, 0, 55, &[]);
        assert_eq!(date.caption.segments(), ["", "", "", "27/10", " Offline "]);
        assert_eq!(date.tooltip, "Tue 27 Oct\nNet offline");
        let tiny = content(&settings, &status, now(), false, 0, 40, &[]);
        assert_eq!(tiny.caption.segments(), [""; 5]);
    }

    #[test]
    fn resource_indicators_have_full_and_bounded_compact_readings() {
        use crate::platform::linux::{NetworkRate, ResourceSnapshot, Usage};
        let settings = PanelPreferences::default();
        let status = StatusSnapshot {
            network: NetworkStatus::Connected {
                interface: "wlan0".into(),
                wireless: true,
                signal: Some(75),
            },
            battery: Some(BatteryStatus {
                percent: 84,
                charging: true,
            }),
            resources: ResourceSnapshot {
                cpu_percent: Some(18),
                ram: Some(Usage {
                    used_bytes: 600,
                    total_bytes: 1000,
                }),
                disk: Some(Usage {
                    used_bytes: 600,
                    total_bytes: 900,
                }),
                network: Some(NetworkRate {
                    received_per_second: 3072,
                    transmitted_per_second: 1024,
                }),
            },
        };
        assert_eq!(
            render(&settings, &status, now(), 300, false),
            "14:05 | Tue 27 Oct | WiFi 75% | Bat 84%+ | CPU 18% | RAM 60% | Disk 67% | Rx 3 KiB/s Tx 1 KiB/s "
        );
        let compact = render(&settings, &status, now(), 49, false);
        for value in [
            "14:05", "27/10", "W75%", "B84%+", "C18%", "M60%", "D67%", "v3K^1K",
        ] {
            assert!(compact.contains(value), "{compact}");
        }
        assert!(compact.len() <= 49);
        for width in 0..128 {
            assert!(render(&settings, &status, now(), width, false).len() <= width);
        }
        let mut hidden = settings;
        hidden.show_cpu = false;
        hidden.show_ram = false;
        hidden.show_disk = false;
        hidden.show_network_usage = false;
        let caption = render(&hidden, &status, now(), 300, false);
        assert!(
            !caption.contains("CPU")
                && !caption.contains("RAM")
                && !caption.contains("Disk")
                && !caption.contains("Rx")
        );
    }

    #[test]
    fn bar_groups_applications_before_status_can_hide_their_menus() {
        let normal = bar_layout(100, 30, &[10, 8]);
        assert!(!normal.grouped_apps);
        assert_eq!(normal.status_width, 30);
        let crowded = bar_layout(80, 45, &[20, 20, 20]);
        assert!(crowded.grouped_apps);
        assert_eq!(crowded.status_width, 36);
        for width in 44..160 {
            let layout = bar_layout(width, 100, &[20, 20, 20]);
            assert!(layout.grouped_apps);
            assert!(layout.status_width + 32 + 6 + 6 <= width);
        }
        assert_eq!(bar_layout(80, 0, &[]).status_width, 0);
    }

    #[test]
    fn formats_clock_date_network_and_battery_with_configurable_visibility() {
        let mut settings = PanelPreferences {
            show_cpu: false,
            show_ram: false,
            show_disk: false,
            show_network_usage: false,
            ..Default::default()
        };
        let status = StatusSnapshot {
            network: NetworkStatus::Connected {
                interface: "wlan0".into(),
                wireless: true,
                signal: Some(75),
            },
            battery: Some(BatteryStatus {
                percent: 84,
                charging: true,
            }),
            ..Default::default()
        };
        assert_eq!(
            render(&settings, &status, now(), 100, false),
            "14:05 | Tue 27 Oct | WiFi 75% | Bat 84%+ "
        );
        settings.use_24_hour = false;
        settings.show_seconds = true;
        settings.show_interface = true;
        settings.date_format = DateFormat::Iso;
        assert_eq!(
            render(&settings, &status, now(), 100, false),
            "02:05:09 PM | 2026-10-27 | WiFi 75% wlan0 | Bat 84%+ "
        );
        settings.show_clock = false;
        settings.show_date = false;
        settings.show_battery = false;
        assert_eq!(
            render(&settings, &status, now(), 100, false),
            "WiFi 75% wlan0 "
        );
        settings.enabled = false;
        assert_eq!(render(&settings, &status, now(), 100, false), "");
        assert_eq!(
            render(&settings, &status, now(), 100, true),
            "System pending "
        );
    }

    #[test]
    fn compact_panel_is_bounded_and_never_invents_a_connection_or_battery() {
        let settings = PanelPreferences {
            show_cpu: false,
            show_ram: false,
            show_disk: false,
            show_network_usage: false,
            ..Default::default()
        };
        let offline = StatusSnapshot {
            network: NetworkStatus::Offline,
            battery: None,
            ..Default::default()
        };
        assert_eq!(
            render(&settings, &offline, now(), 100, false),
            "14:05 | Tue 27 Oct | Net offline "
        );
        for width in 0..80 {
            let caption = render(&settings, &offline, now(), width, true);
            assert!(caption.is_ascii());
            assert!(caption.len() <= width);
            assert!(!caption.contains("Bat"));
        }
        assert_eq!(
            render(&settings, &offline, now(), 17, false),
            "14:05 Offline "
        );
        let mut unknown = offline;
        unknown.network = NetworkStatus::Unavailable;
        assert!(render(&settings, &unknown, now(), 100, false).contains("Net N/A"));
    }

    #[test]
    fn narrow_panel_keeps_connection_before_optional_interface_name() {
        let mut settings = PanelPreferences {
            show_cpu: false,
            show_ram: false,
            show_disk: false,
            show_network_usage: false,
            ..Default::default()
        };
        settings.show_interface = true;
        let status = StatusSnapshot {
            network: NetworkStatus::Connected {
                interface: "verylongwireless".into(),
                wireless: true,
                signal: Some(80),
            },
            battery: None,
            ..Default::default()
        };
        assert_eq!(
            render(&settings, &status, now(), 20, false),
            "14:05 27/10 W80% "
        );
    }
}
