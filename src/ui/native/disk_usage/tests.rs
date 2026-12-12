use super::*;
use crate::config::preferences::Preferences;
use crate::test_support::TestDir;
use crate::ui::theme::build_theme;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::time::{Duration, Instant};

fn finish(control: &mut DiskControl) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while matches!(control.scan, Scan::Scanning(_)) {
        control.poll();
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(matches!(control.scan, Scan::Ready(_)));
}

fn analyzed() -> (TestDir, DiskControl) {
    let dir = TestDir::new();
    fs::create_dir(dir.path().join(".資料")).unwrap();
    fs::write(dir.path().join(".資料/data"), vec![1u8; 32_768]).unwrap();
    fs::write(dir.path().join("plain"), vec![2u8; 16_384]).unwrap();
    fs::File::create(dir.path().join("sparse")).unwrap().set_len(1 << 26).unwrap();
    let mut control = DiskControl::new(dir.path().to_owned()).unwrap();
    control.layout(Size::new(118, 33));
    finish(&mut control);
    (dir, control)
}

fn paint(control: &DiskControl) -> Surface {
    let mut surface = Surface::new(control.page.size.width, control.page.size.height);
    control.on_paint(&mut surface, &build_theme(&Preferences::default().desktop));
    surface
}

fn text(surface: &Surface) -> String {
    (0..surface.size().height as i32).map(|y| {
        (0..surface.size().width as i32).map(|x| surface.char(x, y).unwrap().code).collect::<String>()
    }).collect::<Vec<_>>().join("\n")
}

#[test]
fn split_map_and_list_share_selection_and_reorder_by_size_without_losing_the_path() {
    let (dir, mut control) = analyzed();
    let page = &control.page;
    assert!(page.map.is_some() && page.list.is_some());
    let display = text(&paint(&control));
    for expected in ["Scan complete", "Allocated", "4 entries", "Small", "Large", "Name", "Size", "%", "Selected", "Rescan"] {
        assert!(display.contains(expected), "{expected:?} missing from\n{display}");
    }
    let tile = page.tiles.iter().find(|tile| tile.rows.contains(&1)).unwrap().bounds;
    assert!(control.click(tile.center(), false));
    assert_eq!(control.selected, 1);
    assert!(control.information().contains("plain"));
    let cell = paint(&control);
    assert_eq!(cell.char(tile.left(), tile.top()).unwrap().foreground, Color::RGB(248,250,252));
    control.input(key!("A").into());
    assert_eq!((control.mode, control.selected), (Mode::Apparent, 2));
    control.input(key!("B").into());
    assert_eq!(control.reveal.take(), Some(Reveal { directory: dir.path().to_owned(), file: Some("plain".into()) }));
    control.input(key!("K").into());
    control.input(key!("B").into());
    assert_eq!(control.reveal.take(), Some(Reveal { directory: dir.path().join(".資料"), file: None }));
    control.input(key!("J").into());
    assert_eq!(control.selected, 2);
}

#[test]
fn double_click_enter_backspace_and_breadcrumbs_reuse_scanned_directories() {
    let (dir, mut control) = analyzed();
    let tile = control.page.tiles[0].bounds;
    assert!(control.click(tile.center(), true));
    assert_eq!(control.path, dir.path().join(".資料"));
    assert!(matches!(control.scan, Scan::Ready(_)));
    control.input(key!("Backspace").into());
    assert_eq!(control.path, dir.path());
    let list = control.page.list.unwrap();
    let row = control.page.rows.start;
    assert!(control.click(Point::new(list.left()+2, row), false));
    assert_eq!(control.view, View::List);
    control.input(key!("Enter").into());
    assert_eq!(control.path, dir.path().join(".資料"));
    let parent = control.page.links.iter().rev().find(|link| link.action == Action::Up(1)).unwrap();
    assert!(control.click(Point::new(parent.x, 0), false));
    assert_eq!(control.path, dir.path());
    assert!(matches!(control.scan, Scan::Ready(_)));
    assert!(control.click(Point::new(list.left()+2, row), true));
    assert_eq!(control.path, dir.path().join(".資料"));
    assert!(control.information().contains("data"));
}

#[test]
fn small_layouts_switch_panes_keep_the_selection_visible_and_clip_to_the_client() {
    let dir = TestDir::new();
    for i in 0..50 { fs::write(dir.path().join(format!("file{i:02}")), b"x").unwrap(); }
    let mut control = DiskControl::new(dir.path().to_owned()).unwrap();
    finish(&mut control);
    control.layout(Size::new(88, 10)); // 90x12 including the window frame
    assert!(control.page.map.is_some() && control.page.list.is_some());
    control.layout(Size::new(78, 21));
    assert!(control.page.map.is_some() && control.page.list.is_none());
    control.input(key!("Tab").into());
    assert!(control.page.map.is_none() && control.page.list.is_some());
    control.input(key!("End").into());
    assert_eq!(control.selected, 49);
    assert!(text(&paint(&control)).contains("file49"));
    control.input(key!("Tab").into());
    control.layout(Size::new(36, 7));
    assert!(control.page.map.is_none() && control.page.list.is_some());
    assert!(text(&paint(&control)).contains("file49"));
    control.input(key!("Up").into());
    assert_eq!(control.selected, 48);
    for w in [0, 1, 2, 6, 15, 21, 32, 37, 38, 40, 78, 87, 88, 120] {
        for h in 0..=16 {
            control.layout(Size::new(w, h));
            if w > 0 && h > 0 { paint(&control); }
            assert!(!control.click(Point::new(w as i32, h as i32), true));
        }
    }
    control.layout(Size::new(118, 33));
    assert!(text(&paint(&control)).contains("file48"));
}

#[test]
fn map_keeps_zero_byte_rows_identifiable_and_navigable_even_at_40_by_10() {
    let dir = TestDir::new();
    fs::write(dir.path().join("data"), b"abc").unwrap();
    fs::write(dir.path().join("empty"), b"").unwrap();
    let mut control = DiskControl::new(dir.path().to_owned()).unwrap();
    control.layout(Size::new(38, 8));
    finish(&mut control);
    control.input(key!("A").into());
    control.input(key!("End").into());
    assert_eq!(control.selected, 1);
    assert!(text(&paint(&control)).contains("empty"));
    control.input(key!("Up").into());
    assert_eq!(control.selected, 0);
    assert!(text(&paint(&control)).contains("data"));
}

#[test]
fn split_details_keep_the_filename_and_complete_size_unit_in_a_narrow_pane() {
    let dir = TestDir::new();
    let path = dir.path().join("a long folder name with wide characters 目録");
    fs::create_dir(&path).unwrap();
    fs::File::create(path.join("short")).unwrap().set_len(1023*1024).unwrap();
    let mut control = DiskControl::new(path).unwrap();
    control.layout(Size::new(88, 22));
    finish(&mut control);
    control.input(key!("A").into());
    let display = text(&paint(&control));
    let list = control.page.list.unwrap();
    let row = display.lines().nth(control.page.rows.start as usize).unwrap();
    assert!(row.ends_with("1023.00 KiB 100%"), "{row}");
    let path = display.lines().nth(list.bottom() as usize-1).unwrap();
    assert!(path.trim_end().ends_with("…/short"), "{path}");
}

#[test]
fn compact_status_keeps_the_size_mode_and_information_counts_single_hard_links() {
    let dir = TestDir::new();
    fs::write(dir.path().join("original"), b"1234").unwrap();
    fs::hard_link(dir.path().join("original"), dir.path().join("alias")).unwrap();
    let mut control = DiskControl::new(dir.path().to_owned()).unwrap();
    control.layout(Size::new(34, 7));
    finish(&mut control);
    let info = control.information();
    control.scan = Scan::Canceled(Progress { visited: 123_456, ..Progress::default() });
    for mode in ["Allocated", "Apparent"] {
        let display = text(&paint(&control));
        let line = display.lines().nth(1).unwrap();
        assert!(line.contains("Canceled") && line.contains(mode), "{line}");
        control.input(key!("A").into());
    }
    assert!(info.lines().any(|line| line.ends_with("1 duplicate hard link")), "{info}");
}

#[test]
fn footer_uses_only_complete_shortcuts_and_omits_tab_when_compact() {
    let (_dir, mut control) = analyzed();
    for w in [17, 26, 34, 36, 38, 66, 68, 98, 102, 103] {
        control.layout(Size::new(w, 9));
        let display = text(&paint(&control));
        let footer = display.lines().last().unwrap().trim_end();
        let hints = ["Enter Open", "Backspace Up", "Tab View", "Ctrl+O Folder", "A Size", "R Rescan", "I Info", "B Browser", "Q Close"];
        assert!(footer.starts_with("Enter Open"));
        assert!(footer.split("  ").all(|hint| hints.contains(&hint.trim())), "{w} cells: {footer:?}");
        assert_eq!(footer.contains("Tab View"), w >= 38);
    }
}

#[test]
fn scan_cancel_rescan_error_and_close_never_publish_stale_actions() {
    let (dir, mut control) = analyzed();
    control.input(key!("B").into());
    control.input(key!("R").into());
    assert!(control.reveal.is_none());
    assert!(text(&paint(&control)).contains("Scanning"));
    control.input(key!("Escape").into());
    assert!(text(&paint(&control)).contains("Canceled"));
    assert!(!control.quit && !control.poll());
    fs::write(dir.path().join("more"), b"ok").unwrap();
    control.input(key!("R").into());
    finish(&mut control);
    assert!(text(&paint(&control)).contains("5 entries"));
    control.input(key!("Q").into());
    assert!(control.quit);
    let mut bad = DiskControl::new(dir.path().join("gone")).unwrap();
    bad.layout(Size::new(80, 21));
    let deadline = Instant::now() + Duration::from_secs(5);
    while matches!(bad.scan, Scan::Scanning(_)) {
        bad.poll();
        assert!(Instant::now() < deadline);
    }
    let display = text(&paint(&bad));
    assert!(display.contains("Cannot access") && !display.contains("Scan complete"));
}

#[test]
fn folder_picker_preserves_opaque_paths_and_accepts_relative_paths_and_cached_choices() {
    let lock = crate::test_support::UI_LOCK.lock().unwrap();
    let dir = TestDir::new();
    let current = dir.path().join(std::ffi::OsStr::from_bytes(b"folder \xff"));
    let child = current.join(std::ffi::OsStr::from_bytes(b"child \xfe"));
    fs::create_dir_all(&child).unwrap();
    fs::create_dir(dir.path().join("other folder")).unwrap();
    let choose = |keys: &str| {
        let app = App::debug(80, 24, &format!("Paint.Enable(false)\n{keys}\nKey.Pressed(Escape)")).build().unwrap();
        let mut control = DiskControl::new(current.clone()).unwrap();
        finish(&mut control);
        control.input(key!("Ctrl+O").into());
        let result = (control.path.clone(), matches!(control.scan, Scan::Scanning(_)));
        app.run();
        result
    };
    let canceled = choose("Key.Pressed(Escape)");
    let unchanged = choose("Key.Pressed(Enter)");
    let relative = choose("Key.Pressed(Ctrl+A)\nKey.TypeText('../other folder')\nKey.Pressed(Enter)");
    let cached = choose("Key.Pressed(Tab)\nKey.Pressed(End)\nKey.Pressed(Enter)");
    drop(lock);
    assert_eq!(canceled, (current.clone(), false));
    assert_eq!(unchanged, (current, true));
    assert_eq!(relative, (dir.path().join("other folder"), true));
    assert_eq!(cached, (child, true));
}

#[test]
fn original_path_bytes_survive_zoom_and_browser_reveal() {
    let dir = TestDir::new();
    let folder = dir.path().join(std::ffi::OsStr::from_bytes(b"opaque \xff"));
    fs::create_dir(&folder).unwrap();
    let name = std::ffi::OsStr::from_bytes(b"a\nb\xff");
    fs::write(folder.join(name), b"hello").unwrap();
    let mut control = DiskControl::new(dir.path().to_owned()).unwrap();
    control.layout(Size::new(78, 21));
    finish(&mut control);
    control.input(key!("Enter").into());
    control.input(key!("B").into());
    assert_eq!(control.reveal.take(), Some(Reveal { directory: folder, file: Some(name.into()) }));
    assert!(text(&paint(&control)).contains("a�b�"));
}

#[test]
fn window_defers_hidden_requests_and_reopening_a_directory_replaces_the_snapshot() {
    let _guard = crate::test_support::UI_LOCK.lock().unwrap();
    let app = App::debug(80, 24, "Paint.Enable(false)").timers_count(8).build().unwrap();
    let first = TestDir::new();
    let second = TestDir::new();
    let mut window = DiskUsageWindow::new(Some(first.path().to_owned())).unwrap();
    let handle = window.body;
    finish(window.control_mut(handle).unwrap());
    window.control_mut(handle).unwrap().input(key!("B").into());
    window.set_visible(false);
    let hidden = window.take_reveal();
    window.set_visible(true);
    let revealed = window.take_reveal();
    window.open(second.path().to_owned());
    let location = window.current_path();
    window.control_mut(handle).unwrap().input(key!("Q").into());
    let closing_before_tick = window.is_closing();
    window.control_mut(handle).unwrap().input(key!("B").into());
    let late_reveal = window.take_reveal();
    TimerEvents::on_update(&mut window, 0);
    let closed = window.is_closing();
    app.run();
    assert!(hidden.is_none());
    assert_eq!(revealed, Some(Reveal { directory: first.path().to_owned(), file: None }));
    assert_eq!(location.as_deref(), Some(second.path()));
    assert!(closing_before_tick && closed);
    assert!(late_reveal.is_none());
}
