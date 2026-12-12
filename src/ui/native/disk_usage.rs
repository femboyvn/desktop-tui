use super::Reveal;
use crate::runtime::files::disk_usage::{Kind, Mode, Progress, Scanner, Tree};
use appcui::prelude::*;
use std::path::PathBuf;

mod geometry;
mod picker;
mod tiles;
mod view;
use view::Page;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum View { #[default] Map, List }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action { Up(usize), Choose, Rescan }
enum Scan { Scanning(Progress), Ready(Tree), Canceled(Progress), Failed(String) }

#[CustomControl(overwrite = OnPaint+OnKeyPressed+OnMouseEvent+OnResize)]
struct DiskControl {
    scanner: Scanner,
    scan: Scan,
    path: PathBuf,
    stack: Vec<usize>,
    selected: usize,
    offset: usize,
    mode: Mode,
    view: View,
    page: Page,
    reveal: Option<Reveal>,
    quit: bool,
}

impl DiskControl {
    fn new(path: PathBuf) -> anyhow::Result<Self> {
        let mut scanner = Scanner::new()?;
        scanner.start(path.clone());
        Ok(Self {
            base: ControlBase::new(Layout::fill(), true), scanner, scan: Scan::Scanning(Progress::default()),
            path, stack: vec![0], selected: 0, offset: 0, mode: Mode::default(), view: View::default(),
            page: Page::default(), reveal: None, quit: false,
        })
    }
    fn poll(&mut self) -> bool {
        if !matches!(self.scan, Scan::Scanning(_)) { return false; }
        if let Some(result) = self.scanner.poll() {
            self.scan = match result { Ok(tree) => Scan::Ready(tree), Err(error) => Scan::Failed(format!("{error:#}")) };
            self.layout(self.page.size);
            return true;
        }
        if let Some(progress) = self.scanner.progress() { self.scan = Scan::Scanning(progress); return true; }
        false
    }
    fn start(&mut self, path: PathBuf) {
        self.scanner.start(path.clone());
        self.scan = Scan::Scanning(Progress::default());
        self.path = path;
        self.stack.truncate(1);
        self.reveal = None;
        self.select(0);
        self.layout(self.page.size);
    }
    fn current(&self) -> usize { self.stack.last().copied().unwrap_or(0) }
    fn listing(&self) -> Option<(&Tree, &[usize])> {
        let Scan::Ready(tree) = &self.scan else { return None; };
        Some((tree, tree.children(self.current(), self.mode)))
    }
    fn selection(&self) -> Option<(&Tree, usize)> {
        let (tree, rows) = self.listing()?;
        Some((tree, *rows.get(self.selected)?))
    }
    fn layout(&mut self, size: Size) {
        let mut page = Page::new(size, self.view, &self.path);
        if let Some(map) = page.map && let Some((tree, rows)) = self.listing() {
            let total = tree.node(self.current()).sizes.bytes(self.mode);
            page.tiles = geometry::squarify(map, rows.len(), total, |row| tree.node(rows[row]).sizes.bytes(self.mode));
        }
        self.page = page;
        self.select(self.selected);
    }
    fn select(&mut self, index: usize) {
        let count = self.listing().map_or(0, |(_, rows)| rows.len());
        let visible = self.page.rows.len().max(1);
        self.selected = index.min(count.saturating_sub(1));
        self.offset = self.offset.min(self.selected).max(self.selected.saturating_sub(visible-1)).min(count.saturating_sub(visible));
    }
    fn toggle_size(&mut self) {
        let mode = if self.mode == Mode::Allocated { Mode::Apparent } else { Mode::Allocated };
        if let Some((tree, id)) = self.selection() {
            self.selected = tree.rank(self.current(), id, mode).unwrap_or(0);
        }
        self.mode = mode;
        self.layout(self.page.size);
    }
    fn zoom(&mut self) {
        let Some((tree, id)) = self.selection() else { return; };
        if tree.node(id).kind != Kind::Directory { return; }
        let path = self.path.join(tree.name(id));
        self.stack.push(id);
        self.path = path;
        self.selected = 0;
        self.layout(self.page.size);
    }
    fn up(&mut self, levels: usize) {
        if levels == 0 { return; }
        let Some(parent) = self.path.ancestors().nth(levels) else { return; };
        if levels < self.stack.len() && let Scan::Ready(tree) = &self.scan {
            let len = self.stack.len() - levels;
            self.selected = tree.rank(self.stack[len-1], self.stack[len], self.mode).unwrap_or(0);
            self.stack.truncate(len);
            self.path = parent.to_owned();
            self.layout(self.page.size);
        } else {
            self.start(parent.to_owned());
        }
    }
    fn act(&mut self, action: Action) {
        match action {
            Action::Up(levels) => self.up(levels),
            Action::Choose => {
                if let Some(path) = picker::FolderDialog::new(self).show() { self.start(path); }
            }
            Action::Rescan => self.start(self.path.clone()),
        }
    }
    fn browser_target(&self) -> Reveal {
        let mut target = Reveal { directory: self.path.clone(), file: None };
        if let Some((tree, id)) = self.selection() {
            if tree.node(id).kind == Kind::Directory { target.directory.push(tree.name(id)); }
            else { target.file = Some(tree.name(id).to_owned()); }
        }
        target
    }
    fn input(&mut self, key: Key) -> EventProcessStatus {
        if self.quit { return EventProcessStatus::Processed; }
        if key.value() == key!("Ctrl+O") {
            self.act(Action::Choose);
            return EventProcessStatus::Processed;
        }
        if key.modifier != KeyModifier::None && key.modifier != KeyModifier::Shift { return EventProcessStatus::Ignored; }
        let step = self.page.rows.len().max(1);
        match key.code {
            KeyCode::Q => { self.scanner.cancel(); self.reveal = None; self.quit = true; }
            KeyCode::Escape => if let Scan::Scanning(progress) = &mut self.scan {
                self.scanner.cancel();
                self.scan = Scan::Canceled(std::mem::take(progress));
            },
            KeyCode::R => self.act(Action::Rescan),
            KeyCode::A => self.toggle_size(),
            KeyCode::I => { Information::new(&self.information()).show(); }
            KeyCode::B => self.reveal = Some(self.browser_target()),
            KeyCode::Enter => self.zoom(),
            KeyCode::Backspace => self.up(1),
            KeyCode::Tab => {
                self.view = if self.view == View::Map { View::List } else { View::Map };
                self.layout(self.page.size);
            }
            KeyCode::J => self.select(self.selected + 1),
            KeyCode::K => self.select(self.selected.saturating_sub(1)),
            KeyCode::Home => self.select(0),
            KeyCode::End => self.select(usize::MAX),
            KeyCode::PageDown => self.select(self.selected + step),
            KeyCode::PageUp => self.select(self.selected.saturating_sub(step)),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => {
                // Zero-byte rows have no area in a nonempty map. Use list
                // navigation until the selection has a tile again.
                if self.view == View::Map && self.page.tiles.iter().any(|tile| tile.rows.contains(&self.selected)) {
                    if let Some(row) = geometry::neighbor(&self.page.tiles, self.selected, key.code) { self.select(row); }
                } else if matches!(key.code, KeyCode::Left | KeyCode::Up) { self.select(self.selected.saturating_sub(1)); }
                else { self.select(self.selected + 1); }
            }
            _ => return EventProcessStatus::Ignored,
        }
        EventProcessStatus::Processed
    }
    fn click(&mut self, at: Point, double: bool) -> bool {
        if at.y == 0 && let Some(link) = self.page.links.iter().find(|link| (link.x..link.x+link.width).contains(&at.x)) {
            if !double { self.act(link.action); }
            return true;
        }
        if let Some(tile) = self.page.tiles.iter().find(|tile| tile.bounds.contains(at)) {
            let group = tile.rows.len() > 1;
            self.view = View::Map;
            self.select(tile.rows.start);
            if double && group { self.view = View::List; self.layout(self.page.size); }
            else if double { self.zoom(); }
            return true;
        }
        if self.page.list.is_some_and(|rect| rect.contains(at)) && self.page.rows.contains(&at.y) {
            let row = self.offset + (at.y - self.page.rows.start) as usize;
            if self.listing().is_none_or(|(_, rows)| row >= rows.len()) { return false; }
            self.view = View::List;
            self.select(row);
            if double { self.zoom(); }
            return true;
        }
        false
    }
}

impl OnResize for DiskControl {
    fn on_resize(&mut self, _: Size, size: Size) { self.layout(size); }
}
impl OnPaint for DiskControl {
    fn on_paint(&self, surface: &mut Surface, theme: &Theme) { self.paint(surface, theme); }
}
impl OnKeyPressed for DiskControl {
    fn on_key_pressed(&mut self, key: Key, _: char) -> EventProcessStatus {
        if !self.has_focus() { return EventProcessStatus::Ignored; }
        self.input(key)
    }
}
impl OnMouseEvent for DiskControl {
    fn on_mouse_event(&mut self, event: &MouseEvent) -> EventProcessStatus {
        if self.quit { return EventProcessStatus::Processed; }
        match event {
            MouseEvent::Pressed(data) | MouseEvent::DoubleClick(data) if data.button == MouseButton::Left => {
                self.request_focus();
                if !self.click(Point::new(data.x, data.y), matches!(event, MouseEvent::DoubleClick(_))) {
                    return EventProcessStatus::Ignored;
                }
            }
            MouseEvent::Wheel(MouseWheelDirection::Up) => self.select(self.selected.saturating_sub(3)),
            MouseEvent::Wheel(MouseWheelDirection::Down) => self.select(self.selected + 3),
            _ => return EventProcessStatus::Ignored,
        }
        EventProcessStatus::Processed
    }
}

#[ModalWindow(response = bool, events = ButtonEvents)]
struct Information {}
impl Information {
    fn new(text: &str) -> Self {
        let mut dialog = Self { base: ModalWindow::new("Disk Usage information", layout!("a:c,w:82%,h:80%"), window::Flags::Sizeable) };
        let info = dialog.add(TextArea::new(text, layout!("l:0,r:0,t:0,b:2"), textarea::Flags::ReadOnly | textarea::Flags::ScrollBars));
        dialog.add(Button::with_type("&Close", layout!("a:b,w:12"), button::Type::Flat));
        dialog.base.request_focus_for_control(info);
        dialog
    }
}
impl ButtonEvents for Information {
    fn on_pressed(&mut self, _: Handle<Button>) -> EventProcessStatus { self.exit_with(true); EventProcessStatus::Processed }
}

#[Window(events = TimerEvents+WindowEvents)]
pub(crate) struct DiskUsageWindow { body: Handle<DiskControl>, closing: bool }
impl DiskUsageWindow {
    pub fn new(path: Option<PathBuf>) -> anyhow::Result<Self> {
        let body = DiskControl::new(path.unwrap_or_else(super::image_viewer::home_directory))?;
        let mut window = Self {
            base: Window::new("Disk Usage", layout!("a:c,w:96%,h:90%"), window::Flags::Sizeable),
            body: Handle::None, closing: false,
        };
        window.body = window.add(body);
        window.base.request_focus_for_control(window.body);
        window.timer().ok_or_else(|| anyhow::anyhow!("Disk Usage timer unavailable"))?.start(std::time::Duration::from_millis(75));
        Ok(window)
    }
    pub fn current_path(&self) -> Option<PathBuf> { self.control(self.body).map(|body| body.path.clone()) }
    pub fn open(&mut self, path: PathBuf) {
        let handle = self.body;
        if let Some(body) = self.control_mut(handle) { body.start(path); }
    }
    pub fn take_reveal(&mut self) -> Option<Reveal> {
        if self.is_closing() || !self.is_visible() { return None; }
        let handle = self.body;
        self.control_mut(handle)?.reveal.take()
    }
    pub fn is_closing(&self) -> bool { self.closing || self.control(self.body).is_some_and(|body| body.quit) }
    fn cancel(&mut self) {
        self.closing = true;
        let handle = self.body;
        if let Some(body) = self.control_mut(handle) {
            body.scanner.cancel();
            body.reveal = None;
        }
    }
    pub fn shutdown(&mut self) { self.cancel(); self.close(); }
}
impl TimerEvents for DiskUsageWindow {
    fn on_update(&mut self, _: u64) -> EventProcessStatus {
        if self.closing { return EventProcessStatus::Ignored; }
        let handle = self.body;
        if self.control(handle).is_some_and(|body| body.quit) {
            self.shutdown();
            return EventProcessStatus::Processed;
        }
        if self.is_visible() && self.control_mut(handle).is_some_and(DiskControl::poll) { EventProcessStatus::Processed }
        else { EventProcessStatus::Ignored }
    }
}
impl WindowEvents for DiskUsageWindow {
    fn on_cancel(&mut self) -> ActionRequest { self.cancel(); ActionRequest::Allow }
}

#[cfg(test)]
mod tests;
