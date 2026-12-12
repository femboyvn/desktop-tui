use super::{DiskControl, Kind};
use appcui::prelude::*;
use std::path::{Component, Path, PathBuf};

fn display(path: &Path) -> String { path.to_string_lossy().replace(char::is_control, "�") }

// The built-in tree picker enumerates every ancestor on the UI thread and
// can only represent UTF-8 names. Offer cached locations and a path field,
// leaving filesystem access and error reporting to the scan worker.
#[ModalWindow(response = PathBuf, events = ButtonEvents+WindowEvents+ListBoxEvents)]
pub(super) struct FolderDialog {
    field: Handle<TextField>,
    status: Handle<Label>,
    scan: Handle<Button>,
    paths: Vec<PathBuf>,
    selected: usize,
}

impl FolderDialog {
    pub(super) fn new(control: &DiskControl) -> Self {
        let current = &control.path;
        let mut dialog = Self {
            base: ModalWindow::new("Analyze directory", layout!("a:c,w:90%,h:90%"), window::Flags::Sizeable),
            field: Handle::None, status: Handle::None, scan: Handle::None, paths: Vec::new(), selected: 0,
        };
        // The list draws a scrollbar below its last row when focused.
        dialog.base.set_size_bounds(28, 9, 82, 20);
        dialog.status = dialog.add(Label::new("Absolute or relative path", layout!("l:1,r:1,t:0,h:1")));
        dialog.field = dialog.add(TextField::new(&display(current), layout!("l:1,r:1,t:1,h:1"), textfield::Flags::None));
        dialog.add(Label::new("Quick choices", layout!("l:1,r:1,t:2,h:1")));
        let mut list = ListBox::new(layout!("l:1,r:1,t:3,b:3"), listbox::Flags::ScrollBars);
        let mut add = |path: PathBuf, text: String| {
            if !dialog.paths.contains(&path) { dialog.paths.push(path); list.add(&text); }
        };
        add(current.clone(), "Current folder".into());
        if let Some(path) = current.parent() { add(path.to_owned(), "↑ Parent folder".into()); }
        if let Some(path) = std::env::var_os("HOME").map(PathBuf::from).filter(|path| path.is_absolute()) {
            add(path, "Home folder".into());
        }
        if let Some((tree, rows)) = control.listing() {
            // Include a selected folder outside the shortlist without walking
            // the full directory to find all folders.
            for &id in rows.get(control.selected).into_iter().chain(rows.iter().take(64)) {
                if tree.node(id).kind == Kind::Directory {
                    let name = Path::new(tree.name(id));
                    add(current.join(name), format!("▣ {}", display(name)));
                }
            }
        }
        dialog.add(list);
        dialog.scan = dialog.add(Button::new("&Scan", layout!("l:1,b:0,w:12")));
        dialog.add(Button::new("&Cancel", layout!("r:1,b:0,w:12")));
        dialog.base.request_focus_for_control(dialog.field);
        dialog
    }

    fn submit(&mut self) {
        let text = self.control(self.field).map(|field| field.text()).unwrap_or("");
        if text.is_empty() || text.contains('\0') {
            let handle = self.status;
            if let Some(label) = self.control_mut(handle) { label.set_caption("Enter a folder path"); }
            return;
        }
        let selected = &self.paths[self.selected];
        let entered = Path::new(text);
        // Retain the original bytes even when appending a child to a path
        // containing replacement characters in the text field.
        let path = match entered.strip_prefix(display(selected)) {
            Ok(suffix) => selected.join(suffix),
            Err(_) => self.paths[0].join(entered),
        };
        let mut resolved = PathBuf::new();
        for part in path.components() {
            if part == Component::ParentDir { resolved.pop(); }
            else { resolved.push(part); }
        }
        self.exit_with(resolved);
    }
}

impl ListBoxEvents for FolderDialog {
    fn on_current_item_changed(&mut self, _: Handle<ListBox>, index: usize) -> EventProcessStatus {
        let Some(path) = self.paths.get(index) else { return EventProcessStatus::Ignored; };
        let text = display(path);
        self.selected = index;
        let handle = self.field;
        if let Some(field) = self.control_mut(handle) { field.set_text(&text); }
        EventProcessStatus::Processed
    }
}
impl WindowEvents for FolderDialog { fn on_accept(&mut self) { self.submit(); } }
impl ButtonEvents for FolderDialog {
    fn on_pressed(&mut self, handle: Handle<Button>) -> EventProcessStatus {
        if handle == self.scan { self.submit(); } else { self.exit(); }
        EventProcessStatus::Processed
    }
}
