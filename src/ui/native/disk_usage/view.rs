use super::*;
use super::tiles::{CANVAS, entries_text, size_text, write};
use crate::runtime::files::disk_usage::Sizes;
use std::path::Path;

pub(super) struct Link { pub x: i32, pub width: i32, pub caption: String, pub action: Action }

#[derive(Default)]
pub(super) struct Page {
    pub size: Size,
    pub links: Vec<Link>,
    pub map: Option<Rect>,
    pub list: Option<Rect>,
    pub rows: std::ops::Range<i32>,
    pub tiles: Vec<geometry::Tile>,
    compact: bool,
    details: bool,
    summary: bool,
}

fn columns(text: &str) -> i32 {
    if text.is_ascii() { text.len() as i32 }
    else { tattoy_wezterm_term::Line::from_text(text, &tattoy_wezterm_term::CellAttributes::default(), 0, None).len() as i32 }
}

impl Page {
    pub fn new(size: Size, view: View, path: &Path) -> Self {
        let width = size.width.min(u16::MAX.into()) as i32;
        let height = size.height.min(u16::MAX.into()) as i32;
        let mut page = Self { size: Size::new(width as u32, height as u32), ..Self::default() };
        if width == 0 || height == 0 { return page; }
        // The client excludes one frame cell on each side of the window.
        let split = width >= 88 && height >= 10;
        page.compact = width < 38 || height < 8;
        let list = split || page.compact || view == View::List;
        let map = split || (!page.compact && view == View::Map);
        page.summary = map && !list;
        let top = match height { 1 => 0, 2 | 3 => 1, 4..=9 => 2, _ => 3 };
        let bottom = height - 1 - i32::from(height >= 6) - i32::from(height >= 15) - i32::from(page.summary);
        if top > 0 { page.toolbar(path, width); }
        let list_x = if split { width - (width / 3).clamp(30, 52) } else { 0 };
        if map { page.map = Some(Rect::new(0, top, if split { list_x-2 } else { width-1 }, bottom)); }
        if list {
            let rect = Rect::new(list_x, top, width-1, bottom);
            page.list = Some(rect);
            page.details = rect.height() >= 10 && rect.width() >= 25;
            let heading = rect.height() >= 3 && rect.width() >= 20;
            page.rows = top + i32::from(heading)..bottom + 1 - if page.details { 4 } else { 0 };
        }
        page
    }

    fn toolbar(&mut self, path: &Path, width: i32) {
        let mut x = 0;
        let buttons = if width >= 52 { ["[↑ Up]", "[Open]", "[Rescan]"] } else { ["[↑]", "[O]", "[R]"] };
        for (caption, action) in buttons.into_iter().zip([Action::Up(1), Action::Choose, Action::Rescan]) {
            let cells = columns(caption);
            if x + cells > width { break; }
            self.links.push(Link { x, width: cells, caption: caption.into(), action });
            x += cells + 1;
        }
        let available = width - x - if width >= 28 { 12 } else { 0 };
        if available < 1 { return; }
        // Build from the end so long paths keep the current directory visible.
        let mut parts = Vec::new();
        let mut space = available;
        for (levels, ancestor) in path.ancestors().enumerate() {
            let mut caption = ancestor.file_name().unwrap_or(ancestor.as_os_str()).to_string_lossy().replace(char::is_control, "�");
            if levels != 0 && ancestor.parent().is_some() { caption.push('/'); }
            let mut cells = columns(&caption);
            if cells > space && levels != 0 {
                if space >= 2 { parts.push((String::from("…/"), 2, levels)); }
                break;
            }
            cells = cells.min(space);
            parts.push((caption, cells, levels));
            space -= cells;
            if space == 0 { break; }
        }
        for (caption, width, levels) in parts.into_iter().rev() {
            self.links.push(Link { x, width, caption, action: Action::Up(levels) });
            x += width;
        }
    }
}

fn bold(mut attr: CharAttribute) -> CharAttribute { attr.flags |= CharFlags::Bold; attr }

fn percent(bytes: u64, total: u64) -> String {
    if bytes == 0 || total == 0 { return "0%".into(); }
    let share = 100.0 * bytes as f64 / total as f64;
    if share < 1.0 { "<1%".into() } else { format!("{share:.0}%") }
}

impl DiskControl {
    fn status(&self, compact: bool) -> (String, Sizes) {
        let count = |n: usize| if compact { n.to_string() } else { entries_text(n) };
        match &self.scan {
            Scan::Ready(tree) => {
                let node = tree.node(self.current());
                let report = &tree.report;
                let mut message = if !node.incomplete {
                    if compact { "Done" } else { "Scan complete" }.to_owned()
                } else { "Incomplete".to_owned() };
                if node.incomplete && !compact {
                    if report.entry_limit { message.push_str(" · entry limit"); }
                    if report.too_deep > 0 { message.push_str(" · depth limit"); }
                    if report.unreadable > 0 { message.push_str(&format!(" · {} unreadable", report.unreadable)); }
                }
                (format!("{message}  {}", count(node.entries)), node.sizes)
            }
            Scan::Scanning(p) => (format!("Scanning  {}", count(p.visited)), p.sizes),
            Scan::Canceled(p) => {
                let label = if compact { "Canceled" } else { "Canceled · incomplete" };
                (format!("{label}  {}", count(p.visited)), p.sizes)
            }
            Scan::Failed(_) => ("Scan failed".into(), Sizes::default()),
        }
    }
    pub(super) fn information(&self) -> String {
        let (status, mut sizes) = self.status(false);
        let mut path = self.path.clone();
        let mut details = String::new();
        if let Scan::Ready(tree) = &self.scan {
            if let Some((_, id)) = self.selection() {
                path.push(tree.name(id));
                let node = tree.node(id);
                sizes = node.sizes;
                details = match node.kind {
                    Kind::Directory => format!("Folder · {}", entries_text(node.entries)),
                    Kind::File => "File".into(),
                    Kind::Duplicate => "Hard link · data counted under another name".into(),
                };
                if node.incomplete { details.push_str(" · incomplete"); }
                let share = percent(sizes.bytes(self.mode), tree.node(self.current()).sizes.bytes(self.mode));
                details.push_str(&format!("\n{share} of this folder"));
            }
            let report = &tree.report;
            let plural = if report.duplicates == 1 { "" } else { "s" };
            details.push_str(&format!("\n\nWhole scan\n{} unreadable · {} too deep\n{} skipped · {} duplicate hard link{plural}",
                report.unreadable, report.too_deep, report.skipped, report.duplicates));
            if report.entry_limit { details.push_str("\nEntry limit reached"); }
        }
        if let Scan::Failed(error) = &self.scan { details = error.replace(char::is_control, "�"); }
        format!("{}\n\nAllocated  {} ({} bytes)\nApparent   {} ({} bytes)\n{status}\n{details}",
            path.to_string_lossy().replace(char::is_control, "�"), size_text(sizes.allocated), sizes.allocated, size_text(sizes.apparent), sizes.apparent)
    }

    pub(super) fn paint(&self, surface: &mut Surface, theme: &Theme) {
        let w = self.page.size.width as i32;
        let h = self.page.size.height as i32;
        if w == 0 || h == 0 { return; }
        surface.fill_rect(Rect::new(0, 0, w-1, h-1), Character::with_attributes(' ', theme.window.normal));
        let (status, sizes) = self.status(false);
        if h > 1 {
            for (index, link) in self.page.links.iter().enumerate() {
                let attr = if index < 3 { theme.button.regular.text.normal }
                    else if link.action == Action::Up(0) { bold(theme.text.normal) } else { theme.text.normal };
                write(surface, link.x, 0, link.width, &link.caption, attr);
            }
            if w >= 28 {
                let total = size_text(sizes.bytes(self.mode));
                write(surface, w-total.len() as i32, 0, 11, &total, bold(theme.text.normal));
            }
        }
        if h >= 4 {
            let mode = if self.mode == Mode::Allocated { "Allocated" } else { "Apparent" };
            let status = if columns(&status) + 4 + mode.len() as i32 > w { self.status(true).0 } else { status };
            let status = format!("● {status}  {mode}");
            write(surface, 0, 1, w, &status, theme.text.normal);
            if w >= columns(&status) + 23 {
                let left = w - 21;
                write(surface, left, 1, 5, "Small", theme.text.inactive);
                for i in 0..5 {
                    let attr = CharAttribute::with_color(tiles::swatch(i as f64 / 4.0), theme.window.normal.background);
                    surface.write_char(left+6+i*2, 1, Character::with_attributes('■', attr));
                }
                write(surface, w-5, 1, 5, "Large", theme.text.inactive);
            }
        }
        let line = Character::with_attributes('─', theme.lines.normal);
        if h >= 10 { surface.fill_horizontal_line(0, 2, w-1, line); }
        if h >= 15 { surface.fill_horizontal_line(0, h-2, w-1, line); }
        if h >= 6 {
            let hints: &[&str] = if matches!(self.scan, Scan::Scanning(_)) {
                &["Esc Cancel   Ctrl+O Open   Q Close", "Esc Cancel  Q Close", "Esc Cancel"]
            } else if self.page.compact {
                &["Enter Open  A Size  R Rescan  I Info", "Enter Open  A Size  R Rescan", "Enter Open  A Size", "Enter Open"]
            } else {
                &["Enter Open   Backspace Up   Tab View   Ctrl+O Folder   A Size   R Rescan   I Info   B Browser   Q Close",
                  "Enter Open   Backspace Up   Tab View   A Size   R Rescan   B Browser",
                  "Enter Open  Tab View  A Size  I Info"]
            };
            if let Some(hint) = hints.iter().find(|hint| hint.len() <= w as usize) {
                write(surface, 0, h-1, w, hint, theme.text.normal);
            }
        }
        if let Some(map) = self.page.map { self.paint_map(surface, map, sizes); }
        if let Some(list) = self.page.list {
            if self.page.map.is_some() {
                surface.fill_vertical_line(list.left()-1, list.top(), list.bottom(), Character::with_attributes('│', theme.lines.normal));
            }
            self.paint_list(surface, theme, list, sizes);
        }
    }
}

impl DiskControl {
    fn empty_message(&self) -> String {
        match &self.scan {
            Scan::Scanning(p) => format!("Scanning {}", p.current.display()),
            Scan::Canceled(_) => "Canceled · press R to rescan".into(),
            Scan::Failed(error) => error.clone(),
            Scan::Ready(tree) if tree.node(self.current()).incomplete => "Incomplete · no readable entries".into(),
            Scan::Ready(_) => "Empty folder".into(),
        }
    }

    fn paint_map(&self, surface: &mut Surface, map: Rect, sizes: Sizes) {
        let attr = CharAttribute::with_color(Color::RGB(248,250,252), CANVAS);
        surface.fill_rect(map, Character::with_attributes(' ', attr));
        if let Scan::Scanning(p) = &self.scan {
            let name = self.path.file_name().unwrap_or(self.path.as_os_str()).to_string_lossy();
            let label = tiles::Label { name: &name, entries: Some(p.visited), bytes: sizes.bytes(self.mode), selected: false };
            tiles::paint(surface, map, label, None);
            if map.height() >= 7 {
                write(surface, map.left()+2, map.center_y(), map.width() as i32-4, &self.empty_message(),
                    CharAttribute::with_color(attr.foreground, Color::RGB(74,79,88)));
            }
            return;
        }
        if self.page.tiles.is_empty() {
            write(surface, map.left()+1, map.top(), map.width() as i32-1, &self.empty_message(), attr);
            return;
        }
        let Some((tree, rows)) = self.listing() else { return; };
        let largest = tree.node(rows[0]).sizes.bytes(self.mode);
        for tile in &self.page.tiles {
            let id = rows[tile.rows.start];
            let node = tree.node(id);
            let group = tile.rows.len() > 1;
            let name = if group { "Others".into() } else { tree.name(id).to_string_lossy() };
            let entries = if group { Some(tile.rows.len()) } else { (node.kind == Kind::Directory).then_some(node.entries) };
            let label = tiles::Label { name: &name, entries, bytes: tile.bytes, selected: tile.rows.contains(&self.selected) };
            tiles::paint(surface, tile.bounds, label, Some(largest));
        }
        if self.page.summary && let Some((tree, id)) = self.selection() {
            let size = size_text(tree.node(id).sizes.bytes(self.mode));
            let name = tree.name(id).to_string_lossy();
            let w = map.width() as i32;
            surface.fill_horizontal_line(0, map.bottom()+1, w-1, Character::with_attributes(' ', attr));
            write(surface, 1, map.bottom()+1, w-size.len() as i32-3, &name, bold(attr));
            write(surface, w-size.len() as i32-1, map.bottom()+1, size.len() as i32, &size, attr);
        }
    }

    fn paint_list(&self, surface: &mut Surface, theme: &Theme, list: Rect, sizes: Sizes) {
        let (x, w) = (list.left(), list.width() as i32);
        let draw_row = |surface: &mut Surface, y, name: &str, size: &str, share: &str, attr| {
            let name_x = x + i32::from(w >= 6) * 2;
            let mut end = x + w;
            if w >= 24 {
                write(surface, end-share.len() as i32, y, 4, share, attr);
                end -= 5;
            }
            if w >= 17 {
                write(surface, end-size.len() as i32, y, size.len() as i32, size, attr);
                end -= 12;
            }
            write(surface, name_x, y, end-name_x, name, attr);
        };
        if self.page.rows.start > list.top() {
            let mut attr = bold(theme.text.normal);
            if self.view == View::List && self.page.map.is_some() { attr.flags |= CharFlags::Underline; }
            draw_row(surface, list.top(), "Name", "Size", "%", attr);
        }
        let Some((tree, rows)) = self.listing().filter(|(_, rows)| !rows.is_empty()) else {
            write(surface, x, self.page.rows.start, w, &self.empty_message(), theme.text.normal);
            return;
        };
        let total = sizes.bytes(self.mode);
        for (index, y) in (self.offset..rows.len()).zip(self.page.rows.clone()) {
            let id = rows[index];
            let node = tree.node(id);
            let selected = index == self.selected;
            let attr = if selected { theme.list_current_item.selected } else { theme.text.normal };
            if selected {
                surface.fill_horizontal_line(x, y, list.right(), Character::with_attributes(' ', attr));
                if w >= 6 { surface.write_char(x, y, Character::with_attributes('>', bold(attr))); }
            }
            let mut name = tree.name(id).to_string_lossy().into_owned();
            if node.kind == Kind::Directory { name.push('/'); }
            if node.incomplete { name.insert_str(0, "! "); }
            let bytes = node.sizes.bytes(self.mode);
            draw_row(surface, y, &name, &size_text(bytes), &percent(bytes, total), attr);
        }
        if self.page.details {
            let id = rows[self.selected];
            let node = tree.node(id);
            let title = format!("Selected  {} / {}", self.selected+1, rows.len());
            let path = self.path.join(tree.name(id));
            let mut path = path.to_string_lossy();
            if columns(&path) > w-1 { path = format!("…/{}", tree.name(id).to_string_lossy()).into(); }
            let details = match node.kind {
                Kind::Directory => entries_text(node.entries),
                Kind::Duplicate => "Hard link · counted elsewhere".into(),
                Kind::File => format!("{} bytes", node.sizes.bytes(self.mode)),
            };
            let y = list.bottom()-3;
            surface.fill_horizontal_line(x, y, list.right(), Character::with_attributes('─', theme.lines.normal));
            write(surface, x+1, y+1, w-1, &title, bold(theme.text.normal));
            write(surface, x+1, y+2, w-1, &path, theme.text.normal);
            write(surface, x+1, y+3, w-1, &details, theme.text.inactive);
        }
    }
}
