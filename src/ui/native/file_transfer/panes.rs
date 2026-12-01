use super::{Command, Item, Kind, Side};
use crate::runtime::transfer::{CopyTarget, FileProgress, display_bytes, file_count};
use appcui::prelude::*;
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Pane {
    path: Option<PathBuf>,
    entries: Vec<Item>,
    selected: usize, first: usize,
    marked: HashSet<OsString>,
}

impl Pane {
    fn list(&mut self, path: PathBuf, entries: Vec<Item>) {
        if self.path.as_ref() == Some(&path) {
            let selected = self.entries.get(self.selected).map(|item| &item.name);
            self.selected = entries.iter().position(|item| Some(&item.name) == selected)
                .unwrap_or_else(|| self.selected.min(entries.len().saturating_sub(1)));
            let names: HashSet<_> = entries.iter().map(|item| &item.name).collect();
            self.marked.retain(|name| names.contains(name));
        } else {
            self.selected = 0;
            self.first = 0;
            self.marked.clear();
        }
        self.path = Some(path);
        self.entries = entries;
    }

    fn names(&self) -> Vec<OsString> {
        if self.marked.is_empty() {
            self.entries.get(self.selected).map(|item| item.name.clone()).into_iter().collect()
        } else {
            self.entries.iter().filter(|item| self.marked.contains(&item.name))
                .map(|item| item.name.clone()).collect()
        }
    }

    fn move_selection(&mut self, delta: isize) {
        self.selected = self.selected.saturating_add_signed(delta).min(self.entries.len().saturating_sub(1));
    }
    fn reveal(&mut self, rows: usize) {
        let rows = rows.max(1);
        self.first = self.first.min(self.entries.len().saturating_sub(rows));
        self.first = self.first.clamp(self.selected.saturating_add(1).saturating_sub(rows), self.selected);
    }
}

pub(super) enum Action { Connect, Sites, Cancel, Details, Submit(Command) }

#[derive(Clone, Copy, PartialEq)]
enum Tool { Connection, Sites, Copy, Cancel, Refresh, Details }

struct ButtonArea { tool: Tool, label: &'static str, x: usize, y: usize }

struct Drag { from: Side, cursor: Option<(i32,i32)> }
struct DropTarget<'a> { directory: &'a Path, entry: Option<&'a Item> }

#[CustomControl(overwrite = OnPaint+OnKeyPressed+OnMouseEvent+OnResize+OnFocus)]
pub(super) struct Panes {
    local: Pane, remote: Pane, active: Side, size: Size, pending: Option<Action>,
    pub(super) connected: bool, pub(super) connecting: bool, pub(super) busy: bool,
    pub(super) status: String, pub(super) error: bool,
    progress: Option<FileProgress>,
    drag: Option<Drag>,
}

impl Panes {
    pub(super) fn new() -> Self {
        Self {
            base: ControlBase::new(Layout::fill(),true),
            local: Pane::default(), remote: Pane::default(), active: Side::Local,
            size: Size::new(0,0), pending: None, connected: false, connecting: false, busy: true,
            progress: None, drag: None, status: "Choose Connect to open a remote folder.".into(), error: false,
        }
    }
    fn pane(&self, side: Side) -> &Pane { match side { Side::Local => &self.local, Side::Remote => &self.remote } }
    fn pane_mut(&mut self, side: Side) -> &mut Pane { match side { Side::Local => &mut self.local, Side::Remote => &mut self.remote } }
    pub(super) fn list(&mut self, side: Side, path: PathBuf, entries: Vec<Item>) { self.drag = None; self.pane_mut(side).list(path,entries); self.reveal(); }
    pub(super) fn suspend(&mut self) { self.drag = None; self.pending = None; }
    pub(super) fn disconnected(&mut self) { self.drag = None; self.connected = false; self.connecting = false; self.remote = Pane::default(); }
    pub(super) fn take_action(&mut self) -> Option<Action> { self.pending.take() }
    pub(super) fn notice(&mut self, message: String, error: bool) { self.drag = None; self.progress = None; self.status = message; self.error = error; }

    pub(super) fn show_progress(&mut self, progress: FileProgress) {
        self.status = format!("{} copied · {}",file_count(progress.completed),progress.file);
        self.error = false;
        self.progress = Some(progress);
    }
    pub(super) fn details(&self) -> String {
        match &self.progress {
            Some(file) => format!("{}\n{}",meter(file,0),self.status),
            None => self.status.clone(),
        }
    }

    fn toolbar(&self) -> Vec<ButtonArea> {
        let connection = if self.connected || self.connecting { "[F2 Disconnect]" } else { "[F2 Connect]" };
        let copy = if self.active == Side::Local { "[F5 Upload]" } else { "[F5 Download]" };
        let mut x = 0;
        let mut y = 0;
        [(Tool::Connection,connection), (Tool::Sites,"[F3 Sites]"), (Tool::Copy,copy),
         (Tool::Cancel,"[F8 Cancel]"), (Tool::Refresh,"[Ctrl+R Refresh]"), (Tool::Details,"[F1 Info]")]
            .into_iter().map(|(tool,label)| {
                let width = match tool { Tool::Connection => 15, Tool::Copy => 13, _ => label.len() };
                if x > 0 && x + width > self.size.width as usize { x = 0; y += 1; }
                let button = ButtonArea { tool, label, x, y };
                x += width + 1;
                button
            }).collect()
    }
    fn header_row(&self) -> usize { self.toolbar().last().map_or(0,|button| button.y + 1) }
    fn rows(&self) -> usize { (self.size.height as usize).saturating_sub(self.header_row() + 3) }
    fn reveal(&mut self) {
        let rows = self.rows();
        self.local.reveal(rows); self.remote.reveal(rows);
    }
    fn columns(&self) -> Vec<(Side,usize,usize)> {
        let width = self.size.width as usize;
        if width < 56 { return vec![(self.active,0,width)]; }
        let middle = width / 2;
        vec![(Side::Local,0,middle),(Side::Remote,middle+1,width-middle-1)]
    }
    fn ready_to_copy(&self) -> bool {
        self.connected && self.local.path.is_some() && self.remote.path.is_some()
    }
    fn drop_target(&self, from: Side, x: i32, y: i32) -> Option<DropTarget<'_>> {
        let (x,y) = (usize::try_from(x).ok()?,usize::try_from(y).ok()?);
        let header = self.header_row();
        if y < header || y >= (self.size.height as usize).saturating_sub(2) { return None; }
        let (side,_,_) = self.columns().into_iter().find(|&(side,left,width)| side != from && x >= left && x < left+width)?;
        let pane = self.pane(side);
        let entry = y.checked_sub(header+1).and_then(|row| pane.entries.get(pane.first+row));
        if let Some(entry) = entry {
            match entry.kind {
                Kind::Directory => {}
                Kind::Other => return None,
                Kind::File => {
                    let source = self.pane(from);
                    let grabbed = source.entries.get(source.selected)?;
                    if grabbed.kind != Kind::File || (source.marked.contains(&grabbed.name) && source.marked.len() > 1) {
                        return None;
                    }
                }
            }
        }
        Some(DropTarget { directory:pane.path.as_deref()?,entry })
    }
    fn finish_drag(&mut self, data: &MouseEventData) {
        let Some(drag) = self.drag.take() else { return; };
        if data.button != MouseButton::Left || self.busy || self.pending.is_some() || !self.ready_to_copy() { return; }
        let Some(target) = self.drop_target(drag.from,data.x,data.y) else { return; };
        let pane = self.pane(drag.from);
        let Some(entry) = pane.entries.get(pane.selected) else { return; };
        let names = if pane.marked.contains(&entry.name) { pane.names() } else { vec![entry.name.clone()] };
        let target = target.entry.map(|entry| {
            if entry.kind == Kind::File { CopyTarget::File(entry.name.clone()) }
            else { CopyTarget::Directory(entry.name.clone()) }
        });
        self.pending = Some(Action::Submit(Command::Copy { from:drag.from,names,target }));
    }
    fn tool(&mut self, tool: Tool) {
        if self.pending.is_some() { return; }
        let action = match tool {
            Tool::Connection if self.connected || self.connecting => Action::Submit(Command::Disconnect),
            Tool::Cancel if self.busy => Action::Cancel,
            Tool::Details => Action::Details,
            _ if self.busy => return,
            Tool::Connection => Action::Connect,
            Tool::Sites => Action::Sites,
            Tool::Cancel => return,
            Tool::Copy => {
                let names = self.pane(self.active).names();
                if !self.ready_to_copy() {
                    self.notice("Connect and open both folders before copying.".into(),true);
                    return;
                }
                if names.is_empty() { self.notice("Choose a file or folder to copy.".into(),true); return; }
                Action::Submit(Command::Copy { from: self.active, names, target: None })
            }
            Tool::Refresh => {
                let Some(path) = &self.pane(self.active).path else { return; };
                Action::Submit(Command::List(self.active,path.clone()))
            }
        };
        self.pending = Some(action);
    }
    fn navigate(&mut self, parent: bool) {
        if self.busy || self.pending.is_some() { return; }
        let pane = self.pane(self.active);
        let Some(current) = &pane.path else { return; };
        let path = if parent {
            let Some(parent) = current.parent() else { return; };
            parent.to_owned()
        } else {
            let Some(entry) = pane.entries.get(pane.selected) else { return; };
            if entry.kind != Kind::Directory { return; }
            current.join(&entry.name)
        };
        self.pending = Some(Action::Submit(Command::List(self.active,path)));
    }
    fn toggle_mark(&mut self) {
        let pane = self.pane_mut(self.active);
        if let Some(item) = pane.entries.get(pane.selected) && !pane.marked.remove(&item.name) {
            pane.marked.insert(item.name.clone());
        }
    }
    fn select_at(&mut self, x: usize, y: usize) -> bool {
        let Some((side,_,_)) = self.columns().into_iter().find(|(_,left,width)| x >= *left && x < left+width) else { return false; };
        self.active = side;
        let Some(row) = y.checked_sub(self.header_row()+1) else { return false; };
        let rows = self.rows();
        if row >= rows { return false; }
        let pane = self.pane_mut(side);
        let index = pane.first+row;
        if index >= pane.entries.len() { return false; }
        pane.selected = index;
        true
    }
}

// At small widths keep the percentage ahead of the byte counts and optional bar.
fn meter(file:&FileProgress,width:usize) -> String {
    let direction = match file.from { Side::Local => "Upload", Side::Remote => "Download" };
    let amount = display_bytes(file.transferred);
    let Some(total) = file.size.filter(|&n| n >= file.transferred) else { return format!("{direction}  {amount} transferred"); };
    if total == 0 { return format!("{direction}  {amount} (empty file)"); }
    let percent = u128::from(file.transferred) * 100 / u128::from(total);
    let mut label = format!("{direction}  {percent}%  {amount} / {}",display_bytes(total));
    let cells = width.saturating_sub(label.len() + 4).min(40);
    if cells >= 4 {
        let filled = (percent as usize * cells) / 100;
        label.push_str(&format!("  [{}{}]","#".repeat(filled),"-".repeat(cells-filled)));
    }
    label
}

// Paint only whole terminal graphemes within each pane, including when paths contain wide glyphs.
fn line(surface: &mut Surface, x: usize, y: usize, width: usize, text: &str, attr: CharAttribute) {
    let text = text.replace(char::is_control," ");
    let cells = tattoy_wezterm_term::Line::from_text(&text,&tattoy_wezterm_term::CellAttributes::default(),0,None);
    let mut column = 0;
    for cell in cells.visible_cells() {
        if column + cell.width() > width { break; }
        surface.write_grapheme((x+column) as i32,y as i32,cell.str(),cell.width(),attr);
        column += cell.width();
    }
}

impl OnPaint for Panes {
    fn on_paint(&self, surface: &mut Surface, theme: &Theme) {
        let width = self.size.width as usize;
        let height = self.size.height as usize;
        surface.clear(Character::with_attributes(' ',theme.window.normal));
        if width == 0 || height == 0 { return; }
        for button in self.toolbar() {
            line(surface,button.x,button.y,width.saturating_sub(button.x),button.label,theme.text.enphasized_1);
        }
        let header_row = self.header_row();
        let rows = self.rows();
        for (side,left,width) in self.columns() {
            let pane = self.pane(side);
            let name = if side == Side::Local { "Local" } else { "Remote" };
            let header = format!("{} {name} {}",if side == self.active { "▶" } else { " " },
                pane.path.as_deref().map(|dir| dir.to_string_lossy()).unwrap_or_default());
            line(surface,left,header_row,width,&header,theme.text.enphasized_1);
            if rows == 0 { continue; }
            if pane.entries.is_empty() {
                let message = if pane.path.is_some() { "(empty)" } else if side == Side::Remote && !self.connected { "(disconnected)" } else { "(loading)" };
                line(surface,left,header_row+1,width,message,theme.text.inactive);
            }
            let start = pane.first;
            for (row,item) in pane.entries.iter().skip(start).take(rows).enumerate() {
                let selected = pane.selected == start+row && side == self.active;
                let attr = if selected { theme.editor.pressed_or_selected } else { theme.text.normal };
                let prefix = if pane.marked.contains(&item.name) { "[x]" } else { "[ ]" };
                let suffix = match item.kind { Kind::Directory => "/".to_owned(), Kind::File => item.size.map(|bytes| format!("  {bytes} B")).unwrap_or_default(), Kind::Other => "  (special)".into() };
                let label = format!("{prefix} {}{suffix}",item.name.to_string_lossy());
                let y = header_row+1+row;
                if selected { surface.fill_horizontal_line_with_size(left as i32,y as i32,width as u32,Character::with_attributes(' ',attr)); }
                line(surface,left,y,width,&label,attr);
            }
        }
        if let Some(progress) = &self.progress {
            // A short window may only have space for the meter.
            let two_rows = height >= header_row + 3;
            let row = height - if two_rows { 2 } else { 1 };
            line(surface,0,row,width,&meter(progress,width),theme.text.enphasized_1);
            if two_rows { line(surface,0,height-1,width,&self.status,theme.text.normal); }
        } else if height >= header_row + 3 {
            let hint = if width < 56 { "Tab pane  Space mark  Enter open" } else { "Tab pane   Space mark   Enter open   Drag across to copy" };
            line(surface,0,height-2,width,hint,theme.text.inactive);
            if let Some(drag) = &self.drag && let Some((x,y)) = drag.cursor {
                let message = match self.drop_target(drag.from,x,y) {
                    Some(DropTarget { directory,entry:Some(entry) }) if entry.kind == Kind::File =>
                        format!("Release to overwrite {}",directory.join(&entry.name).display()),
                    Some(DropTarget { directory,entry:Some(entry) }) =>
                        format!("Release to copy into {}",directory.join(&entry.name).display()),
                    Some(DropTarget { directory,entry:None }) => format!("Release to copy into {}",directory.display()),
                    None => "Drop onto a compatible destination · Esc cancels".into(),
                };
                line(surface,0,height-1,width,&message,theme.text.enphasized_1);
            } else {
                line(surface,0,height-1,width,&self.status,if self.error { theme.text.error } else { theme.text.normal });
            }
        }
    }
}
impl OnResize for Panes {
    fn on_resize(&mut self, _: Size, size: Size) { if self.size != size { self.drag = None; } self.size = size; self.reveal(); }
}
impl OnFocus for Panes { fn on_lose_focus(&mut self) { self.drag = None; } }
impl OnKeyPressed for Panes {
    fn on_key_pressed(&mut self, key: Key, _: char) -> EventProcessStatus {
        if self.drag.take().is_some() && key.value() == key!("Escape") { return EventProcessStatus::Processed; }
        let rows = self.rows().max(1) as isize;
        match key.value() {
            key!("F1") => self.tool(Tool::Details),
            key!("F2") => self.tool(Tool::Connection),
            key!("F3") => self.tool(Tool::Sites),
            key!("F5") => self.tool(Tool::Copy),
            key!("F8") => self.tool(Tool::Cancel),
            key!("Ctrl+R") => self.tool(Tool::Refresh),
            key!("Tab") | key!("Shift+Tab") => self.active = if self.active == Side::Local { Side::Remote } else { Side::Local },
            key!("Left") => self.active = Side::Local,
            key!("Right") => self.active = Side::Remote,
            key!("Up") => self.pane_mut(self.active).move_selection(-1),
            key!("Down") => self.pane_mut(self.active).move_selection(1),
            key!("PageUp") => self.pane_mut(self.active).move_selection(-rows),
            key!("PageDown") => self.pane_mut(self.active).move_selection(rows),
            key!("Home") => self.pane_mut(self.active).selected = 0,
            key!("End") => self.pane_mut(self.active).move_selection(isize::MAX),
            key!("Enter") => self.navigate(false),
            key!("Back") => self.navigate(true),
            key!("Space") => self.toggle_mark(),
            _ => return EventProcessStatus::Ignored,
        }
        self.reveal();
        EventProcessStatus::Processed
    }
}
impl OnMouseEvent for Panes {
    fn on_mouse_event(&mut self, event: &MouseEvent) -> EventProcessStatus {
        match event {
            MouseEvent::Pressed(data) | MouseEvent::DoubleClick(data) if data.button == MouseButton::Left && data.x >= 0 && data.y >= 0 => {
                self.drag = None;
                self.request_focus();
                let (x,y) = (data.x as usize,data.y as usize);
                if let Some(button) = self.toolbar().into_iter().find(|b| b.y == y && x >= b.x && x < b.x+b.label.len()) {
                    self.tool(button.tool);
                } else if y+1 == self.size.height as usize { self.tool(Tool::Details); }
                else if self.select_at(x,y) {
                    if matches!(event,MouseEvent::DoubleClick(_)) { self.navigate(false); }
                    else if self.columns().len() == 2 && !self.busy && self.pending.is_none() && self.ready_to_copy() {
                        self.drag = Some(Drag { from:self.active,cursor:None });
                    }
                }
            }
            MouseEvent::Drag(data) if data.button == MouseButton::Left => {
                let Some(drag) = &mut self.drag else { return EventProcessStatus::Ignored; };
                drag.cursor = Some((data.x,data.y));
            }
            MouseEvent::Released(data) if self.drag.is_some() => self.finish_drag(data),
            MouseEvent::Leave | MouseEvent::Pressed(_) if self.drag.is_some() => self.drag = None,
            MouseEvent::WheelAt(data) => {
                self.drag = None;
                if let Some((side,_,_)) = self.columns().into_iter().find(|(_,left,width)| data.x >= *left as i32 && data.x < (left+width) as i32) {
                    self.active = side;
                    match data.direction { MouseWheelDirection::Up => self.pane_mut(side).move_selection(-3),
                        MouseWheelDirection::Down => self.pane_mut(side).move_selection(3), _ => return EventProcessStatus::Ignored }
                }
            }
            _ => return EventProcessStatus::Ignored,
        }
        self.reveal();
        EventProcessStatus::Processed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::UI_LOCK;
    use std::ffi::OsStr;
    use std::sync::{Arc, atomic::{AtomicUsize,Ordering}};

    fn item(name: &str, kind: Kind) -> Item { Item { name: name.into(), kind, size: None } }
    fn panes() -> Panes {
        let mut view = Panes::new();
        view.connected = true;
        view.busy = false;
        view.list(Side::Local,"/home/sam".into(),vec![item("reports",Kind::Directory),item("notes",Kind::File),item("table",Kind::File)]);
        view.list(Side::Remote,"/srv".into(),vec![item("incoming",Kind::Directory),item("result",Kind::File)]);
        view
    }

    fn left(x:i32,y:i32) -> MouseEventData {
        MouseEventData { x,y,button:MouseButton::Left,modifier:KeyModifier::None }
    }
    #[test]
    fn dragging_between_panes_uses_the_grabbed_selection_and_hovered_folder() {
        let _lock = UI_LOCK.lock().unwrap();
        let app = App::debug(100,24,"").build().unwrap();
        let mut view = panes();
        view.on_resize(Size::default(),Size::new(98,21));
        let row = view.header_row() as i32 + 1;
        view.local.marked.extend([OsString::from("reports"),OsString::from("notes")]);
        view.on_mouse_event(&MouseEvent::Pressed(left(3,row+1)));
        view.on_mouse_event(&MouseEvent::Drag(left(55,row)));
        assert!(view.take_action().is_none());
        let mut surface = Surface::new(98,21);
        view.on_paint(&mut surface,&Theme::default());
        let footer:String = (0..98).map(|x|surface.char(x,20).unwrap().code).collect();
        assert!(footer.contains("Release to copy into /srv/incoming"));
        view.on_mouse_event(&MouseEvent::Released(left(55,row)));
        let Some(Action::Submit(Command::Copy { from:Side::Local,names,target })) = view.take_action() else { panic!("Expected upload"); };
        assert_eq!(names,[OsString::from("reports"),OsString::from("notes")]);
        assert!(matches!(target,Some(CopyTarget::Directory(folder)) if folder == "incoming"));
        view.on_mouse_event(&MouseEvent::Released(left(55,row)));
        assert!(view.take_action().is_none());

        // An unmarked source and a drop on blank space work even with other entries marked.
        view.on_mouse_event(&MouseEvent::Pressed(left(3,row+2)));
        view.on_mouse_event(&MouseEvent::Released(left(55,row+5)));
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::Copy { from:Side::Local,names,target:None })) if names == [OsStr::new("table")]));
        view.on_mouse_event(&MouseEvent::Pressed(left(55,row+1)));
        view.on_mouse_event(&MouseEvent::Released(left(3,row)));
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::Copy { from:Side::Remote,names,target:Some(CopyTarget::Directory(folder)) })) if names == [OsStr::new("result")] && folder == "reports"));
        app.run();
    }

    #[test]
    fn dropping_one_regular_file_on_another_targets_the_exact_name() {
        let _lock = UI_LOCK.lock().unwrap();
        let app = App::debug(100,24,"").build().unwrap();
        let mut view = panes();
        view.on_resize(Size::default(),Size::new(98,21));
        let row = view.header_row() as i32 + 1;
        view.local.marked.extend([OsString::from("reports"),OsString::from("notes")]);
        for source in [row,row+1] {
            view.on_mouse_event(&MouseEvent::Pressed(left(3,source)));
            view.on_mouse_event(&MouseEvent::Released(left(55,row+1)));
            assert!(view.take_action().is_none());
        }
        view.on_mouse_event(&MouseEvent::Pressed(left(3,row+2)));
        view.on_mouse_event(&MouseEvent::Drag(left(55,row+1)));
        let mut surface = Surface::new(98,21);
        view.on_paint(&mut surface,&Theme::default());
        let footer:String = (0..98).map(|x|surface.char(x,20).unwrap().code).collect();
        assert!(footer.contains("Release to overwrite /srv/result"));
        view.on_mouse_event(&MouseEvent::Released(left(55,row+1)));
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::Copy { from:Side::Local,names,target:Some(CopyTarget::File(file)) })) if names == [OsStr::new("table")] && file == "result"));
        app.run();
    }

    #[test]
    fn drag_rejects_invalid_targets_and_discards_interrupted_gestures() {
        let _lock = UI_LOCK.lock().unwrap();
        let app = App::debug(100,24,"").build().unwrap();
        let mut view = panes();
        let size = Size::new(98,21);
        view.on_resize(Size::default(),size);
        let row = view.header_row() as i32 + 1;
        for (x,y) in [(3,row),(49,row),(55,0),(55,19),(55,20),(-1,row),(98,row)] {
            view.on_mouse_event(&MouseEvent::Pressed(left(3,row)));
            view.on_mouse_event(&MouseEvent::Released(left(x,y)));
            assert!(view.take_action().is_none(),"Unexpected drop at {x}, {y}");
        }
        for cancel in 0..6 {
            view.on_mouse_event(&MouseEvent::Pressed(left(3,row)));
            view.on_mouse_event(&MouseEvent::Drag(left(55,row)));
            match cancel {
                0 => { assert!(view.on_key_pressed(key!("Escape").into(),'\0') == EventProcessStatus::Processed); }
                1 => view.on_lose_focus(),
                2 => view.list(Side::Remote,"/changed".into(),vec![]),
                3 => view.suspend(),
                4 => view.on_resize(size,Size::new(78,20)),
                _ => view.busy = true,
            }
            view.on_mouse_event(&MouseEvent::Released(left(55,row)));
            assert!(view.take_action().is_none());
            view.on_resize(view.size,size);
        }
        view.busy = false;
        view.disconnected();
        view.on_mouse_event(&MouseEvent::Pressed(left(3,row)));
        assert!(view.drag.is_none());
        app.run();
    }
    #[Desktop(events = DesktopEvents, overwrite = OnResize)]
    struct KeyProbe { window: Handle<Window>, view: Handle<Panes>, observed: Arc<AtomicUsize> }
    impl DesktopEvents for KeyProbe {
        fn on_start(&mut self) {
            let mut window = Window::new("File Transfer",layout!("d:f"),window::Flags::None);
            self.view = window.add(panes());
            window.request_focus_for_control(self.view);
            self.window = self.add_window(window);
        }
    }
    impl OnResize for KeyProbe {
        fn on_resize(&mut self, _: Size, size: Size) {
            let (side,names,bit) = match size.width {
                79 => (Side::Local,vec![OsString::from("reports"),"notes".into()],1),
                38 => (Side::Remote,vec![OsString::from("result")],2),
                _ => return,
            };
            if self.observed.fetch_or(bit,Ordering::Relaxed) & bit != 0 { return; }
            let handle = self.view;
            let window = self.window; let view = self.window_mut(window).unwrap().control_mut(handle).unwrap();
            assert!(view.has_focus());
            let Some(Action::Submit(Command::Copy { from,names: paths,target:None })) = view.take_action() else {
                panic!("No copy command at width {}. Active {:?}, status {}",size.width,view.active,view.status);
            };
            assert_eq!(from,side); assert_eq!(paths,names);
        }
    }
    #[test]
    fn tab_and_f5_route_marked_upload_and_selected_download_through_focused_control() {
        let _lock = UI_LOCK.lock().unwrap();
        let observed = Arc::new(AtomicUsize::new(0));
        let desktop = KeyProbe { base: Desktop::new(), window: Handle::None, view: Handle::None, observed: observed.clone() };
        App::debug(80,24,"Paint.Enable(false)\nKey.Pressed(Space)\nKey.Pressed(Down)\nKey.Pressed(Space)\nKey.Pressed(Down)\nKey.Pressed(F5)\nResize(79,24)\nResize(40,12)\nKey.Pressed(Tab)\nKey.Pressed(Down)\nKey.Pressed(F5)\nResize(38,12)")
            .desktop(desktop).build().unwrap().run();
        assert_eq!(observed.load(Ordering::Relaxed),3);
    }
    #[test]
    fn mouse_selects_remote_folder_and_toolbar_respects_busy_and_direction() {
        let _lock = UI_LOCK.lock().unwrap();
        let app = App::debug(100,24,"").build().unwrap();
        let mut view = panes();
        view.on_resize(Size::default(),Size::new(98,21));
        let click = |x,y| MouseEventData { x, y, button: MouseButton::Left, modifier: KeyModifier::None };
        let y = (view.header_row()+1) as i32;
        view.on_mouse_event(&MouseEvent::DoubleClick(click(56,y)));
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::List(Side::Remote,path))) if path == std::path::Path::new("/srv/incoming")));
        view.on_key_pressed(key!("Back").into(),'\0');
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::List(Side::Remote,path))) if path == std::path::Path::new("/")));
        let click_tool = |view: &mut Panes,tool: Tool| {
            let area = view.toolbar().into_iter().find(|area| area.tool == tool).unwrap();
            view.on_mouse_event(&MouseEvent::Pressed(click(area.x as i32,area.y as i32)));
        };
        click_tool(&mut view,Tool::Copy);
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::Copy { from: Side::Remote,.. }))));
        click_tool(&mut view,Tool::Sites);
        assert!(matches!(view.take_action(),Some(Action::Sites)));
        view.busy = true;
        click_tool(&mut view,Tool::Copy);
        assert!(view.take_action().is_none());
        click_tool(&mut view,Tool::Cancel);
        assert!(matches!(view.take_action(),Some(Action::Cancel)));
        click_tool(&mut view,Tool::Connection);
        assert!(matches!(view.take_action(),Some(Action::Submit(Command::Disconnect))));
        view.disconnected(); view.busy = false;
        click_tool(&mut view,Tool::Connection);
        assert!(matches!(view.take_action(),Some(Action::Connect)));
        app.run();
    }
    #[test]
    fn progress_handles_unknown_size_empty_files_and_narrow_windows() {
        let mut file = FileProgress { from:Side::Local,file:"clip".into(),completed:0,transferred:2048,size:None };
        assert_eq!(meter(&file,80),"Upload  2.0 KiB transferred");
        file.size = Some(0);
        assert_eq!(meter(&file,80),"Upload  2.0 KiB transferred");
        file.transferred = 0; file.size = Some(0);
        assert_eq!(meter(&file,80),"Upload  0 B (empty file)");
        file.transferred = u64::MAX / 2 + 1; file.size = Some(u64::MAX);
        assert!(meter(&file,20).starts_with("Upload  50%"));
        assert!(!meter(&file,20).contains('['));
    }

    #[test]
    fn narrow_panes_show_active_directory_and_refresh_keeps_marks_by_name() {
        let mut view = panes();
        view.on_resize(Size::default(),Size::new(37,12));
        view.on_key_pressed(key!("Space").into(),' ');
        view.list(Side::Local,"/home/sam".into(),vec![item("first",Kind::File),item("reports",Kind::Directory)]);
        assert_eq!(view.local.names(),vec![OsString::from("reports")]);
        assert_eq!(view.local.selected,1);
        for (key,header,unseen) in [(key!("Right"),"Remote /srv","Local /home"),(key!("Left"),"Local /home/sam","Remote /srv")] {
            view.on_key_pressed(key.into(),'\0');
            let mut surface = Surface::new(37,12); view.on_paint(&mut surface,&Theme::default());
            let row: String = (0..37).map(|x| surface.char(x,view.header_row() as i32).unwrap().code).collect();
            assert!(row.contains(header),"{row}"); assert!(!row.contains(unseen));
        }
        for (w,h) in [(0,0),(1,1),(20,4)] {
            view.on_resize(view.size,Size::new(w,h)); view.on_paint(&mut Surface::new(w,h),&Theme::default());
        }
    }
}
