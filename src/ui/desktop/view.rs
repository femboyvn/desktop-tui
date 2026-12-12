use self::mydesktop::Commands;
use super::activity::ActivityDialog;
use super::confirm_system_action::ConfirmSystemAction;
use super::desk_cat::DeskCat;
use super::help::{help_window, HelpWindow};
use super::panel::{self, PanelContent, PanelItems};
use crate::config::preferences::Preferences;
use crate::config::time_tools::TimeChoices;
use crate::config::Shortcut;
use crate::config::catalog::{self, AppId, GameKind};
use crate::platform::linux::{StatusMonitor, SystemAction, SystemActionRunner, SystemActions};
use crate::ui::locking::{LockSetupDialog, TerminalLockScreen};
use crate::ui::preferences::PreferencesDialog;
use crate::ui::terminal::{TuiWindow, LaunchContext, TerminalAction};
use super::open_with::OpenWithDialog;
use crate::ui::native::{self, ImageWindow, BrowserWindow, DiskUsageWindow, MusicWindow, GameWindow, PdfWindow, PaintWindow, KanbanWindow, KanbanAction, AiChatWindow, TransferWindow, CalendarWindow, ClockWindow};
use crate::ui::build_theme;
use appcui::prelude::appbar::MenuButton;
use appcui::prelude::menu::{Command, SingleChoice};
use appcui::prelude::*;
use appcui::ui::appbar::Side;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "workflow.rs"]
mod workflow;
#[path = "workspaces.rs"]
mod workspaces;
use workspaces::{WorkspaceMember, SessionJob, SessionResult};
use crate::config::session::{self, Session, SavedLaunch};
use crate::runtime::latest::LatestWorker;
use crate::runtime::activity::ActivityLog;

#[Desktop(
    events = [AppBarEvents, MenuEvents, DesktopEvents, TimerEvents],
    overwrite = OnPaint+OnResize,
    commands = [Help, Preference, Palette, NewTerminal, ConfigureShortcut, LauncherManager, Diagnostics, Activity, Workspace1, Workspace2, Workspace3, Workspace4, RestoreSession, TerminalLock, ScreenLock, Shutdown, Restart, Exit, NoArrange, Cascade, Vertical, Horizontal, Grid, AppVisibilityToggle, OpenApp, CloseApp, AppCommand, SelectWindow, LaunchApplication, FocusWindow, HideWindow, CloseWindow, WindowCommands, BackgroundWindows, None]
)]
pub struct MyDesktop {
    desk_cat: DeskCat,
    pub preferences: Preferences,
    settings_path: PathBuf,
    shortcut_dir: Option<PathBuf>,
    launcher_enabled: Vec<bool>,
    members: Vec<WorkspaceMember>,
    active_workspace: u8,
    terminal_launches: Vec<(Handle<TuiWindow>,SavedLaunch)>,
    session_path: Option<PathBuf>,
    session_worker: Option<LatestWorker<SessionJob,SessionResult>>,
    saved_session: Option<Session>,
    saving_exit: bool,
    exit_saved: bool,
    session_loading: bool,
    exit_waiting: bool,
    session_writable: bool,
    session_declined: bool,
    restore_queue: std::collections::VecDeque<crate::config::session::SavedWindow>,
    restore_errors: Vec<String>,
    restore_workspace: u8,
    startup_warning: Option<String>,
    system_actions: SystemActions,
    terminal_locked: bool,
    activity: ActivityLog,
    pub arrange_method: Option<desktop::ArrangeWindowsMethod>,
    pub desktop_menu: Handle<MenuButton>,
    application_menu: Handle<MenuButton>,
    application_commands: Vec<(Handle<Command>, AppId)>,
    additional_commands: Vec<(Handle<Command>, usize, String, Vec<String>)>,
    pub arrange_menu: Handle<MenuButton>,
    pub separator: Handle<appbar::Separator>,
    visibility_items: Vec<Handle<Command>>,
    pub app_menues: Vec<Handle<Menu>>,
    window_tasks: Vec<WindowTask>,
    window_order: Vec<WindowTarget>,
    help_windows: Vec<Handle<HelpWindow>>,
    application_root: Handle<Menu>,
    apps_menu: Handle<Menu>,
    background_menu: Handle<Menu>,
    background_entry: Handle<Command>,
    window_selectors: Vec<(Handle<Command>, WindowTarget)>,
    pub shortcuts: Vec<Shortcut>,
    pub app_windows: HashMap<usize, Handle<TuiWindow>>,
    image_window: Handle<ImageWindow>,
    browser_window: Handle<BrowserWindow>,
    disk_usage_window: Handle<DiskUsageWindow>,
    music_window: Handle<MusicWindow>,
    pdf_window: Handle<PdfWindow>,
    clock_window: Handle<ClockWindow>,
    calendar_window: Handle<CalendarWindow>,
    time_choices: Rc<TimeChoices>,
    transfer_window: Handle<TransferWindow>,
    ai_window: Handle<AiChatWindow>,
    paint_window: Handle<PaintWindow>,
    kanban_windows: Vec<Handle<KanbanWindow>>,
    kanban_files: crate::runtime::kanban::OpenFiles,
    last_kanban: Option<Handle<KanbanWindow>>,
    guard_queue: std::collections::VecDeque<WindowTarget>,
    guard_current: Option<WindowTarget>,
    pending_desktop: Option<DesktopIntent>,
    game_windows: HashMap<GameKind, Handle<GameWindow>>,
    document_windows: Vec<Handle<TuiWindow>>,
    panel_items: PanelItems,
    status: StatusMonitor,
    apps_button: Handle<MenuButton>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum WindowTarget {
    DiskUsage(Handle<DiskUsageWindow>),
    Clock(Handle<ClockWindow>), Calendar(Handle<CalendarWindow>),
    Transfer(Handle<TransferWindow>), AiChat(Handle<AiChatWindow>), Kanban(Handle<KanbanWindow>), Paint(Handle<PaintWindow>), Terminal(Handle<TuiWindow>), Browser(Handle<BrowserWindow>), Image(Handle<ImageWindow>), Music(Handle<MusicWindow>), Pdf(Handle<PdfWindow>), Game(Handle<GameWindow>), Help(Handle<HelpWindow>),
}
#[derive(Clone, PartialEq)]
struct WindowInfo { target: WindowTarget, caption: String, visible: bool, shortcut: Option<usize> }
struct WindowTask {
    info: WindowInfo, button: Handle<MenuButton>, menu: Handle<Menu>,
    focus: Handle<Command>, hide: Handle<Command>, close: Handle<Command>, commands: Option<Handle<Command>>,
}
fn taskbar_caption(title: &str) -> String {
    let title = if title.is_empty() { "Window" } else { title };
    let caption = if title.chars().count() > 30 { title.chars().take(29).collect::<String>() + "…" } else { title.to_owned() };
    caption.replace('&', "&&")
}

#[derive(Clone, Copy)]
enum DesktopIntent { Exit, Power(SystemAction) }

struct LockVisibility {
    tools: Vec<(WindowTarget, bool)>,
    transfer: Option<(Handle<TransferWindow>,bool)>,
    ai: Option<(Handle<AiChatWindow>,bool)>,
    kanban: Vec<(Handle<KanbanWindow>, bool)>,
    paint: Option<(Handle<PaintWindow>, bool)>,
    terminals: Vec<(Handle<TuiWindow>, bool)>,
    help: Vec<(Handle<HelpWindow>, bool)>,
    image: Option<(Handle<ImageWindow>, bool)>,
    browser: Option<(Handle<BrowserWindow>, bool)>,
    music: Option<(Handle<MusicWindow>, bool)>,
    pdf: Option<(Handle<PdfWindow>, bool)>,
    games: Vec<(Handle<GameWindow>, bool)>,
}

impl MyDesktop {
    pub fn set_shortcut_dir(&mut self, path: PathBuf) { self.shortcut_dir = Some(path); self.session_path = session::session_path(); }
    pub fn load_time_choices(&mut self) -> Rc<TimeChoices> {
        if let Some(path) = self.session_path.as_ref().map(|path| path.with_file_name("time-tools.toml")) {
            match TimeChoices::open(path.clone()) {
                Ok(choices) => self.time_choices = Rc::new(choices),
                Err(error) => {
                    let warning = format!("Cannot load {}. Clock and calendar choices will last for this session.\n{error:#}", path.display());
                    self.startup_warning = Some(match self.startup_warning.take() {
                        Some(existing) => format!("{existing}\n{warning}"),
                        None => warning,
                    });
                }
            }
        }
        Rc::clone(&self.time_choices)
    }
    pub fn new(
        shortcuts: Vec<Shortcut>,
        preferences: Preferences,
        settings_path: PathBuf,
        startup_warning: Option<String>,
        runner: Arc<dyn SystemActionRunner>,
    ) -> Self {
        let shortcuts = catalog::with_starters(shortcuts);
        let launcher_enabled = vec![true; shortcuts.len()];
        Self {
            base: Desktop::new(),
            desk_cat: DeskCat::new(Instant::now()),
            preferences,
            settings_path,
            shortcut_dir: None, launcher_enabled,
            members: Vec::new(), active_workspace: 0, terminal_launches: Vec::new(),
            session_path: None, session_worker: None, saved_session: None, saving_exit: false, exit_saved: false,
            session_loading: false, exit_waiting: false, session_writable: true,
            session_declined: false,
            restore_queue: std::collections::VecDeque::new(), restore_errors: Vec::new(), restore_workspace: 0,
            startup_warning,
            system_actions: SystemActions::new(runner),
            terminal_locked: false,
            activity: ActivityLog::default(),
            arrange_method: None,
            desktop_menu: Handle::None,
            separator: Handle::None,
            arrange_menu: Handle::None,
            application_menu: Handle::None,
            application_commands: Vec::new(),
            additional_commands: Vec::new(),
            visibility_items: vec![Handle::None; shortcuts.len()],
            app_menues: vec![Handle::None; shortcuts.len()],
            window_tasks: Vec::new(), window_order: Vec::new(), help_windows: Vec::new(),
            application_root: Handle::None, apps_menu: Handle::None, background_menu: Handle::None,
            background_entry: Handle::None, window_selectors: Vec::new(),
            app_windows: HashMap::new(),
            panel_items: PanelItems::default(),
            image_window: Handle::None,
            browser_window: Handle::None,
            disk_usage_window: Handle::None,
            music_window: Handle::None,
            pdf_window: Handle::None,
            clock_window: Handle::None,
            calendar_window: Handle::None,
            time_choices: Rc::default(),
            transfer_window: Handle::None,
            ai_window: Handle::None,
            paint_window: Handle::None, pending_desktop: None,
            kanban_windows: Vec::new(), kanban_files: Default::default(), last_kanban: None,
            guard_queue: Default::default(), guard_current: None,
            game_windows: HashMap::new(),
            document_windows: Vec::new(),
            status: StatusMonitor::default(),
            apps_button: Handle::None,
            shortcuts,
        }
    }

    fn toss_yarn(&mut self, target: Option<Point>) -> bool {
        self.preferences.desk_cat_enabled && !self.terminal_locked && self.desk_cat.toss(target, Instant::now())
    }

    pub fn apply_preferences(&mut self, preferences: Preferences) {
        App::set_theme(build_theme(&preferences.desktop));
        for handle in self.terminal_handles() {
            if let Some(window) = self.window_mut(handle) {
                window.apply_palette(&preferences.terminal);
            }
        }
        let image = self.image_window;
        if let Some(window) = self.window_mut(image) { window.apply_background(preferences.desktop.surface); }
        let pdf = self.pdf_window;
        if let Some(window) = self.window_mut(pdf) { window.apply_background(preferences.desktop.surface); }
        self.preferences = preferences;
        self.refresh_time_windows();
        self.refresh_panel();
    }

    fn track_window(&mut self, target: WindowTarget) {
        self.members.push(WorkspaceMember { target, workspace: self.active_workspace, hidden: false });
        self.window_order.push(target);
        if let Some(method) = self.arrange_method { self.arrange_workspace(method); }
        self.sync_taskbar();
    }
    fn window_info(&self, target: WindowTarget) -> Option<WindowInfo> {
        let (caption, visible, shortcut) = match target {
            WindowTarget::Terminal(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                let shortcut = self.app_windows.iter().find(|(_, value)| **value == handle).map(|(index, _)| *index);
                let caption = shortcut.map_or_else(|| window.application_title().to_owned(), |index| self.shortcuts[index].name.clone());
                (caption, window.is_visible(), shortcut)
            }
            WindowTarget::Browser(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                ("File Browser".into(), window.is_visible(), None)
            }
            WindowTarget::DiskUsage(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                ("Disk Usage".into(), window.is_visible(), None)
            }
            WindowTarget::Image(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                let title = window.title().split(" — ").next().unwrap_or("Image Viewer");
                let caption = if title == "Image Viewer" { title.to_owned() } else { format!("Image Viewer: {title}") };
                (caption, window.is_visible(), None)
            }
            WindowTarget::Clock(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(), window.is_visible(), None)
            }
            WindowTarget::Calendar(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(), window.is_visible(), None)
            }
            WindowTarget::Transfer(handle) => {
                let window = self.windowt(handle)?; if window.is_closing() { return None; }
                ("File Transfer".into(),window.is_visible(),None)
            }
            WindowTarget::AiChat(handle) => {
                let window = self.windowt(handle)?; if window.is_closing() { return None; }
                (window.title().to_owned(),window.is_visible(),None)
            }
            WindowTarget::Kanban(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(),window.is_visible(),None)
            }
            WindowTarget::Paint(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(), window.is_visible(), None)
            }
            WindowTarget::Pdf(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(), window.is_visible(), None)
            }
            WindowTarget::Music(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(), window.is_visible(), None)
            }
            WindowTarget::Game(handle) => {
                let window = self.windowt(handle)?;
                if window.is_closing() { return None; }
                (window.title().to_owned(), window.is_visible(), None)
            }
            WindowTarget::Help(handle) => ("Help".into(), self.windowt(handle)?.is_visible(), None),
        };
        let caption = match self.members.iter().find(|member| member.target == target) {
            Some(member) if member.workspace != self.active_workspace => format!("{caption} [workspace {}]",member.workspace+1),
            _ => caption,
        };
        Some(WindowInfo { target, caption, visible, shortcut })
    }
    fn focus_window(&mut self, target: WindowTarget) {
        self.reveal_workspace(target);
        if let Some(window) = self.target_base_mut(target) {
            window.set_visible(true);
            window.request_focus();
        }
        self.refresh_time_windows();
        if let Some(method) = self.arrange_method { self.arrange_workspace(method); }
    }
    fn hide_window(&mut self, target: WindowTarget) {
        if let Some(member) = self.members.iter_mut().find(|member| member.target == target) { member.hidden = true; }
        self.suspend_target(target);
        if let Some(window) = self.target_base_mut(target) { window.set_visible(false); }
    }
    fn close_window(&mut self, target: WindowTarget) {
        if matches!(target,WindowTarget::Paint(_)|WindowTarget::Kanban(_)|WindowTarget::AiChat(_)) {
            if self.pending_desktop.is_some() { return; }
            self.focus_window(target);
        }
        match target {
            WindowTarget::Terminal(handle) => if let Some(window) = self.window_mut(handle) { window.close_command(); },
            WindowTarget::Clock(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::Calendar(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::DiskUsage(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::Transfer(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::Browser(handle) => if let Some(window) = self.window_mut(handle) { window.close(); },
            WindowTarget::Image(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::Music(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::AiChat(handle) => if let Some(window) = self.window_mut(handle) { window.request_close(); },
            WindowTarget::Kanban(handle) => if let Some(window) = self.window_mut(handle) { window.request_close(); },
            WindowTarget::Paint(handle) => if let Some(window) = self.window_mut(handle) { window.request_close(); },
            WindowTarget::Pdf(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::Game(handle) => if let Some(window) = self.window_mut(handle) { window.shutdown(); },
            WindowTarget::Help(handle) => if let Some(window) = self.window_mut(handle) { window.close(); },
        }
    }
    fn rebuild_window_menu(&mut self, handle: Handle<Menu>, entries: &[WindowInfo]) {
        if let Some(menu) = self.menu_mut(handle) { menu.clear(); }
        // AppCUI keyboard navigation supports at most128 rows per menu.
        if entries.len() <= 100 {
            for entry in entries {
                let Some(menu) = self.menu_mut(handle) else { return; };
                let item = menu.add(Command::new(&entry.caption.replace('&', "&&"), Key::None, Commands::SelectWindow));
                self.window_selectors.push((item, entry.target));
            }
            return;
        }
        for (page, chunk) in entries.chunks(100).enumerate() {
            let mut menu = Menu::new();
            for entry in chunk {
                let item = menu.add(Command::new(&entry.caption.replace('&', "&&"), Key::None, Commands::SelectWindow));
                self.window_selectors.push((item, entry.target));
            }
            // Register the child before borrowing its parent; registration can
            // grow the menu registry and move the parent's storage.
            let submenu = menu::SubMenu::new(&format!("Windows {}–{}", page * 100 + 1, page * 100 + chunk.len()), menu);
            if let Some(root) = self.menu_mut(handle) { root.add(submenu); }
        }
    }

    fn sync_taskbar(&mut self) -> bool {
        if self.terminal_locked || self.apps_menu.is_none() { return false; }
        let infos: Vec<_> = self.window_order.iter().filter_map(|target| self.window_info(*target)).collect();
        if self.window_tasks.iter().map(|task| &task.info).eq(infos.iter()) { return false; }
        let old = std::mem::take(&mut self.window_tasks);
        for task in old {
            if infos.iter().any(|info| info.target == task.info.target) { self.window_tasks.push(task); }
            else { self.unregister_menu(task.menu); self.appbar().remove(task.button); }
        }
        self.window_order = infos.iter().map(|info| info.target).collect();
        self.members.retain(|member| infos.iter().any(|info| info.target == member.target));
        self.terminal_launches.retain(|(handle,_)| infos.iter().any(|info| info.target == WindowTarget::Terminal(*handle)));
        for info in &infos {
            let caption = taskbar_caption(&info.caption);
            if let Some(task) = self.window_tasks.iter_mut().find(|task| task.info.target == info.target) {
                let button = task.button;
                task.info = info.clone();
                if let Some(button) = self.appbar().get_mut(button) { button.set_caption(&caption); }
            } else {
                let mut menu = Menu::new();
                let focus = menu.add(Command::new("Focus", Key::None, Commands::FocusWindow));
                let hide = menu.add(Command::new("Hide (run in background)", Key::None, Commands::HideWindow));
                let close = menu.add(Command::new("Close", Key::None, Commands::CloseWindow));
                let commands = info.shortcut.filter(|index| self.launcher_enabled[*index] && !self.shortcuts[*index].taskbar.additional_commands.is_empty())
                    .map(|_| menu.add(Command::new("App commands...", Key::None, Commands::WindowCommands)));
                let menu = self.register_menu(menu);
                let button = self.appbar().add(MenuButton::with_handle(&caption, menu, 6, Side::Left));
                self.window_tasks.push(WindowTask { info: info.clone(), button, menu, focus, hide, close, commands });
            }
        }
        self.window_selectors.clear();
        let visible: Vec<_> = infos.iter().filter(|info| info.visible).cloned().collect();
        let hidden: Vec<_> = infos.iter().filter(|info| !info.visible).cloned().collect();
        self.rebuild_window_menu(self.apps_menu, &visible);
        self.rebuild_window_menu(self.background_menu, &hidden);
        let root = self.application_root;
        let item = self.background_entry;
        if let Some(item) = self.menuitem_mut(root, item) { item.set_enabled(!hidden.is_empty()); }
        self.panel_items.request_layout(self.appbar());
        true
    }

    fn panel_content(&self) -> PanelContent {
        let widths = self.window_tasks.iter().filter(|task| task.info.visible)
            .map(|task| taskbar_caption(&task.info.caption).chars().count() + 2).collect::<Vec<_>>();
        panel::content(
            &self.preferences.panel, &self.status.snapshot, chrono::Local::now().naive_local(),
            self.system_actions.is_pending(), self.activity.unread(), self.terminal_size().width as usize,
            &widths,
        )
    }

    fn refresh_panel(&mut self) -> bool {
        if self.panel_items.clock.is_none() || self.terminal_locked { return false; }
        let content = self.panel_content();
        self.panel_items.update(self.appbar(), &content, false)
    }

    fn terminal_handles(&self) -> Vec<Handle<TuiWindow>> {
        self.app_windows.values().copied().chain(self.document_windows.iter().copied()).collect()
    }
    fn hide_for_terminal_lock(&mut self) -> LockVisibility {
        self.terminal_locked = true;
        let mut visibility = LockVisibility { tools: Vec::new(), transfer: None, ai: None, kanban: Vec::new(), paint: None, terminals: Vec::new(), help: Vec::new(), image: None, browser: None, music: None, pdf: None, games: Vec::new() };
        for target in self.tool_windows() {
            if let Some(window) = self.target_base_mut(target) {
                visibility.tools.push((target, window.is_visible()));
                window.set_visible(false);
            }
        }
        for handle in self.terminal_handles() {
            if let Some(window) = self.window_mut(handle) {
                visibility.terminals.push((handle, window.is_visible()));
                window.set_visible(false);
            }
        }
        let handle = self.transfer_window; if let Some(window) = self.window_mut(handle) { visibility.transfer = Some((handle,window.is_visible())); window.suspend(); window.set_visible(false); }
        let handle = self.ai_window; if let Some(window) = self.window_mut(handle) { visibility.ai = Some((handle,window.is_visible())); window.set_visible(false); }
        for handle in self.kanban_windows.clone() {
            if let Some(window) = self.window_mut(handle) { visibility.kanban.push((handle,window.is_visible())); window.suspend(); window.set_visible(false); }
        }
        let paint = self.paint_window;
        if let Some(window) = self.window_mut(paint) {
            visibility.paint = Some((paint, window.is_visible()));
            window.suspend(); window.set_visible(false);
        }
        let image = self.image_window;
        if let Some(window) = self.window_mut(image) {
            visibility.image = Some((image, window.is_visible()));
            window.set_visible(false);
        }
        let browser = self.browser_window;
        if let Some(window) = self.window_mut(browser) {
            visibility.browser = Some((browser, window.is_visible()));
            window.set_visible(false);
        }
        let pdf = self.pdf_window;
        if let Some(window) = self.window_mut(pdf) {
            visibility.pdf = Some((pdf, window.is_visible()));
            window.set_visible(false);
        }
        let music = self.music_window;
        if let Some(window) = self.window_mut(music) {
            visibility.music = Some((music, window.is_visible()));
            window.set_visible(false);
        }
        for handle in self.game_windows.values().copied().collect::<Vec<_>>() {
            if let Some(window) = self.window_mut(handle) {
                visibility.games.push((handle, window.is_visible()));
                window.suspend();
                window.set_visible(false);
            }
        }
        for handle in self.help_windows.clone() {
            if let Some(window) = self.window_mut(handle) { visibility.help.push((handle, window.is_visible())); window.set_visible(false); }
        }
        visibility
    }
    fn restore_after_terminal_unlock(&mut self, visibility: LockVisibility) {
        if let Some((handle,visible)) = visibility.transfer && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        if let Some((handle,visible)) = visibility.ai && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        for (handle,visible) in visibility.kanban { if let Some(window) = self.window_mut(handle) { window.set_visible(visible); } }
        if let Some((handle, visible)) = visibility.paint
            && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        for (handle, visible) in visibility.terminals {
            if let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        }
        if let Some((handle, visible)) = visibility.image
            && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        if let Some((handle, visible)) = visibility.browser
            && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        if let Some((handle, visible)) = visibility.pdf
            && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        if let Some((handle, visible)) = visibility.music
            && let Some(window) = self.window_mut(handle) { window.set_visible(visible); }
        for (handle, visible) in visibility.games { if let Some(window) = self.window_mut(handle) { window.set_visible(visible); } }
        for (handle, visible) in visibility.help { if let Some(window) = self.window_mut(handle) { window.set_visible(visible); } }
        for (target, visible) in visibility.tools {
            if let Some(window) = self.target_base_mut(target) { window.set_visible(visible); }
        }
        self.terminal_locked = false;
        self.refresh_time_windows();
        if let Some(method) = self.arrange_method { self.arrange_workspace(method); }
        self.sync_taskbar();
        self.refresh_panel();
    }

    fn lock_terminal(&mut self) {
        let credential = match Preferences::stored_credential(&self.settings_path) {
            Ok(Some(credential)) => credential,
            Ok(None) => {
                let Some(credential) = LockSetupDialog::new().show() else {
                    return;
                };
                credential
            }
            Err(error) => {
                dialogs::error(
                    "Terminal Lock unavailable",
                    &format!(
                        "{error:#}\nNo lock was started. Repair the settings file and its permissions before trying again."
                    ),
                );
                return;
            }
        };
        let visibility = self.hide_for_terminal_lock();
        // Only a verified password restores the desktop. Backend shutdown is not an unlock.
        if TerminalLockScreen::new(credential).show() == Some(true) {
            self.restore_after_terminal_unlock(visibility);
        }
    }

    fn request_system_action(&mut self, action: SystemAction) {
        if self.system_actions.is_pending() {
            dialogs::error(
                "System request pending",
                "Wait for the current system request to finish before sending another.",
            );
            return;
        }
        let confirmed =
            action == SystemAction::Lock || ConfirmSystemAction::new(action).show() == Some(true);
        if confirmed && action != SystemAction::Lock { self.guard_desktop(DesktopIntent::Power(action)); return; }
        if let Err(error) = self.system_actions.request(action, confirmed) {
            dialogs::error("System request failed", &error);
        }
    }

    fn set_document_holds(&mut self,held: bool) {
        let handle = self.ai_window; if let Some(window) = self.window_mut(handle) { window.set_guard_hold(held); }
        let paint = self.paint_window; if let Some(window) = self.window_mut(paint) { window.set_guard_hold(held); }
        for handle in self.kanban_windows.clone() { if let Some(window) = self.window_mut(handle) { window.set_guard_hold(held); } }
    }
    fn guard_desktop(&mut self, intent: DesktopIntent) {
        if self.pending_desktop.is_some() { return; }
        self.guard_queue = self.window_order.iter().copied().filter(|target| matches!(target,WindowTarget::Paint(_)|WindowTarget::Kanban(_)|WindowTarget::AiChat(_)) && self.window_info(*target).is_some()).collect();
        self.pending_desktop = Some(intent); self.set_document_holds(true); self.next_document_guard();
    }
    fn next_document_guard(&mut self) {
        if let Some(target) = self.guard_queue.pop_front() {
            self.guard_current = Some(target); self.focus_window(target);
            match target {
                WindowTarget::Paint(handle) => if let Some(window) = self.window_mut(handle) { window.request_guard(); },
                WindowTarget::AiChat(handle) => if let Some(window) = self.window_mut(handle) { window.request_guard(); },
                WindowTarget::Kanban(handle) => if let Some(window) = self.window_mut(handle) { window.request_guard(); }, _ => {}
            }
        } else if let Some(intent) = self.pending_desktop.take() {
            self.guard_current = None;
            self.complete_desktop(intent);
            if matches!(intent,DesktopIntent::Power(_)) { self.set_document_holds(false); }
        }
    }
    fn complete_desktop(&mut self, intent: DesktopIntent) {
        if matches!(intent,DesktopIntent::Exit) && self.save_before_exit() { return; }
        match intent {
            DesktopIntent::Power(action) => if let Err(error) = self.system_actions.request(action, true) {
                dialogs::error("System request failed", &error);
            },
            DesktopIntent::Exit => {
                self.exit_saved = true;
                for target in self.tool_windows() { self.close_window(target); }
                let transfer = self.transfer_window; if let Some(window) = self.window_mut(transfer) { window.shutdown(); }
                let ai = self.ai_window; if let Some(window) = self.window_mut(ai) { window.shutdown(); }
                for handle in self.kanban_windows.clone() { if let Some(window) = self.window_mut(handle) { window.shutdown(); } }
                let paint = self.paint_window;
                if let Some(window) = self.window_mut(paint) { window.shutdown(); }
                for handle in self.terminal_handles() {
                    if let Some(win) = self.window_mut(handle) {
                        win.close_command();
                    }
                }

                let handle = self.image_window;
                if let Some(window) = self.window_mut(handle) { window.shutdown(); }
                let handle = self.browser_window;
                if let Some(window) = self.window_mut(handle) { window.shutdown(); }
                let handle = self.music_window;
                if let Some(window) = self.window_mut(handle) { window.shutdown(); }
                let handle = self.pdf_window;
                if let Some(window) = self.window_mut(handle) { window.shutdown(); }
                for handle in self.game_windows.values().copied().collect::<Vec<_>>() {
                    if let Some(window) = self.window_mut(handle) { window.shutdown(); }
                }
                self.close();
            }
        }
    }
    fn poll_desktop_guard(&mut self) {
        if self.pending_desktop.is_none() { return; }
        let result = match self.guard_current {
            Some(WindowTarget::Paint(handle)) => match self.window_mut(handle) { Some(window) if !window.is_closing() => window.take_guard_result(),_ => Some(true) },
            Some(WindowTarget::AiChat(handle)) => match self.window_mut(handle) { Some(window) if !window.is_closing() => window.take_guard_result(),_ => Some(true) },
            Some(WindowTarget::Kanban(handle)) => match self.window_mut(handle) { Some(window) if !window.is_closing() => window.take_guard_result(),_ => Some(true) },
            _ => Some(true),
        };
        match result {
            Some(true) => self.next_document_guard(),
            Some(false) => { self.pending_desktop = None; self.guard_current = None; self.guard_queue.clear(); self.set_document_holds(false); },
            None => {},
        }
    }
    fn open_file_transfer(&mut self) -> anyhow::Result<()> {
        let handle = self.transfer_window;
        if self.windowt(handle).is_some_and(|window| !window.is_closing()) {
            self.focus_window(WindowTarget::Transfer(handle));
        } else {
            let mut window = TransferWindow::new()?;
            window.constrain_to(self.desktop_rect().size());
            self.transfer_window = self.add_window(window);
            self.track_window(WindowTarget::Transfer(self.transfer_window));
        }
        Ok(())
    }

    fn open_ai_chat(&mut self) {
        if self.pending_desktop.is_some() { return; }
        let handle = self.ai_window;
        if self.windowt(handle).is_some_and(|window| !window.is_closing()) { self.focus_window(WindowTarget::AiChat(handle)); return; }
        match AiChatWindow::new(self.activity.clone()) {
            Ok(mut window) => { window.constrain_to(self.desktop_rect().size()); let handle = self.add_window(window); self.ai_window = handle; self.track_window(WindowTarget::AiChat(handle)); },
            Err(error) => dialogs::error("Cannot open AI Chat",&format!("{error:#}")),
        }
    }
    fn open_kanban(&mut self,path: Option<PathBuf>) {
        if self.pending_desktop.is_some() { return; }
        self.last_kanban = None;
        // Canonical aliases identify existing windows; file contents and all writes stay in the worker.
        let path = path.map(|path| crate::runtime::kanban::canonical_path(&path).unwrap_or(path));
        if let Some(path) = &path && let Some(handle) = self.kanban_windows.iter().copied().find(|handle| self.windowt(*handle).is_some_and(|window| !window.is_closing() && window.matches_path(path))) {
            self.last_kanban = Some(handle); self.focus_window(WindowTarget::Kanban(handle)); return;
        }
        match KanbanWindow::new(path,self.kanban_files.clone()) {
            Ok(mut window) => { window.constrain_to(self.desktop_rect().size()); let handle = self.add_window(window); self.kanban_windows.push(handle); self.last_kanban = Some(handle); self.track_window(WindowTarget::Kanban(handle)); },
            Err(error) => dialogs::error("Cannot open Kanban",&format!("{error:#}")),
        }
    }
    fn open_paint(&mut self, path: Option<PathBuf>) {
        self.reveal_workspace(WindowTarget::Paint(self.paint_window));
        let handle = self.paint_window;
        if let Some(window) = self.window_mut(handle) && !window.is_closing() {
            if let Some(path) = path { window.open(path); }
            window.set_visible(true); window.request_focus(); return;
        }
        match PaintWindow::new(path) {
            Ok(mut window) => {
                window.constrain_to(self.desktop_rect().size());
                self.paint_window = self.add_window(window);
                self.track_window(WindowTarget::Paint(self.paint_window));
            }
            Err(error) => dialogs::error("Cannot open ASCII Paint", &format!("{error:#}")),
        }
    }

    fn open_image(&mut self, path: Option<PathBuf>) {
        self.reveal_workspace(WindowTarget::Image(self.image_window));
        let handle = self.image_window;
        if let Some(window) = self.window_mut(handle)
            && !window.is_closing() {
            if let Some(path) = path { window.open(path); }
            window.set_visible(true);
            window.request_focus();
            return;
        }
        let Some(path) = path.or_else(native::select_image) else { return; };
        match ImageWindow::new(path, self.preferences.desktop.surface) {
            Ok(window) => { self.image_window = self.add_window(window); self.track_window(WindowTarget::Image(self.image_window)); }
            Err(error) => dialogs::error("Cannot open Image Viewer", &format!("{error:#}")),
        }
    }
    fn open_pdf(&mut self, path: Option<PathBuf>) {
        self.reveal_workspace(WindowTarget::Pdf(self.pdf_window));
        let handle = self.pdf_window;
        if let Some(window) = self.window_mut(handle) && !window.is_closing() {
            if let Some(path) = path { window.open(path); }
            window.set_visible(true);
            window.request_focus();
            return;
        }
        match PdfWindow::new(path, self.preferences.desktop.surface) {
            Ok(window) => { self.pdf_window = self.add_window(window); self.track_window(WindowTarget::Pdf(self.pdf_window)); }
            Err(error) => dialogs::error("Cannot open PDF Reader", &format!("{error:#}")),
        }
    }
    fn open_file(&mut self, path: PathBuf) {
        if let Some(id) = self.file_association(&path) {
            if let Err(error) = self.open_with_application(path,id) { dialogs::error("Cannot open file",&format!("{error:#}")); }
            return;
        }
        if Self::association_key(&path).is_some_and(|key| self.preferences.workflow.file_associations.contains_key(&key)) {
            dialogs::error("Default application unavailable","The saved application is no longer available. Use Open with to choose another application.");
            return;
        }
        if crate::runtime::kanban::is_project(&path) { self.open_kanban(Some(path)); }
        else if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("asciipaint")) { self.open_paint(Some(path)); }
        else if crate::runtime::files::is_image(&path) { self.open_image(Some(path)); }
        else if crate::runtime::files::is_pdf(&path) { self.open_pdf(Some(path)); }
        else if crate::runtime::files::is_audio(&path) { self.open_music(Some(path)); }
        else if let Err(error) = self.open_document(path) { dialogs::error("Cannot open file", &format!("{error:#}")); }
    }
    fn open_browser(&mut self) { self.show_browser(None); }
    fn show_browser(&mut self, reveal: Option<native::Reveal>) {
        let handle = self.browser_window;
        if let Some(window) = self.window_mut(handle) && !window.is_closing() {
            if let Some(target) = reveal { window.reveal(target); }
            self.focus_window(WindowTarget::Browser(handle));
            return;
        }
        match BrowserWindow::new(reveal, self.activity.clone()) {
            Ok(window) => {
                self.browser_window = self.add_window(window);
                self.track_window(WindowTarget::Browser(self.browser_window));
            }
            Err(error) => dialogs::error("Cannot open File Browser", &format!("{error:#}")),
        }
    }
    fn open_disk_usage(&mut self, path: Option<PathBuf>) -> anyhow::Result<()> {
        let handle = self.disk_usage_window;
        if let Some(window) = self.window_mut(handle) && !window.is_closing() {
            if let Some(path) = path { window.open(path); }
            self.focus_window(WindowTarget::DiskUsage(handle));
        } else {
            let mut window = DiskUsageWindow::new(path)?;
            Self::constrain_tool_window(&mut window, self.desktop_rect().size());
            self.disk_usage_window = self.add_window(window);
            self.track_window(WindowTarget::DiskUsage(self.disk_usage_window));
        }
        Ok(())
    }
    fn open_music(&mut self, path: Option<PathBuf>) {
        self.reveal_workspace(WindowTarget::Music(self.music_window));
        let handle = self.music_window;
        if let Some(window) = self.window_mut(handle)
            && !window.is_closing() {
            if let Some(path) = path { window.open(path); }
            window.set_visible(true);
            window.request_focus();
            return;
        }
        match MusicWindow::new() {
            Ok(mut window) => {
                if let Some(path) = path { window.open(path); }
                self.music_window = self.add_window(window);
                self.track_window(WindowTarget::Music(self.music_window));
            }
            Err(error) => dialogs::error("Cannot open Music Player", &format!("{error:#}")),
        }
    }
    fn open_document(&mut self, path: PathBuf) -> anyhow::Result<()> {
        let index = self.shortcuts.iter().enumerate().find(|(index,shortcut)| self.launcher_enabled[*index] && shortcut.name == "Text editor").map(|(index,_)| index)
            .ok_or_else(|| anyhow::anyhow!("Configure a Text editor shortcut to open this file."))?;
        let editor = self.shortcuts[index].clone();
        let title = format!("Text editor — {}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy());
        let window = if editor.working_directory.is_none() {
            TuiWindow::new_with_document(&title,editor.command,editor.args,editor.window,editor.terminal,&self.preferences.terminal,Some(&path))?
        } else { TuiWindow::new_with_context_and_directory(
            &title,
            editor.command.clone(), editor.args.clone(), editor.window.clone(), editor.terminal.clone(),
            &self.preferences.terminal, LaunchContext::Document(&path), editor.working_directory.as_deref(),
        )? };
        let handle = self.add_window(window);
        self.document_windows.push(handle);
        self.remember_terminal(handle,index,LaunchContext::Document(&path),None);
        self.track_window(WindowTarget::Terminal(handle));
        Ok(())
    }

    fn launch_independent(&mut self, index: usize, context: LaunchContext<'_>, title: &str) -> anyhow::Result<()> {
        let shortcut = self.shortcuts.get(index).ok_or_else(|| anyhow::anyhow!("This shortcut is no longer available."))?;
        let window = if shortcut.working_directory.is_none() {
            TuiWindow::new_with_context(title,shortcut.command.clone(),shortcut.args.clone(),shortcut.window.clone(),shortcut.terminal.clone(),&self.preferences.terminal,context)?
        } else { TuiWindow::new_with_context_and_directory(title,shortcut.command.clone(),shortcut.args.clone(),
            shortcut.window.clone(),shortcut.terminal.clone(),&self.preferences.terminal,context,shortcut.working_directory.as_deref())? };
        let handle = self.add_window(window);
        self.document_windows.push(handle);
        self.remember_terminal(handle,index,context,None);
        self.track_window(WindowTarget::Terminal(handle));
        Ok(())
    }
    fn open_with_application(&mut self, path: PathBuf, id: AppId) -> anyhow::Result<()> {
        match id {
            AppId::External(index) => {
                let name = self.shortcuts.get(index).ok_or_else(|| anyhow::anyhow!("This shortcut is no longer available."))?.name.clone();
                let title = format!("{name} — {}",path.file_name().unwrap_or(path.as_os_str()).to_string_lossy());
                self.launch_independent(index,LaunchContext::File(&path),&title)?;
            }
            AppId::ImageViewer => self.open_image(Some(path)), AppId::PdfReader => self.open_pdf(Some(path)),
            AppId::AiChat => self.open_ai_chat(),
            AppId::Kanban => self.open_kanban(Some(path)),
            AppId::MusicPlayer => self.open_music(Some(path)), AppId::AsciiPaint => self.open_paint(Some(path)),
            _ => return Err(anyhow::anyhow!("This application cannot open files.")),
        }
        Ok(())
    }
    fn open_browser_terminal(&mut self, folder: PathBuf) -> anyhow::Result<()> {
        let index = self.shortcuts.iter().enumerate().find(|(index,shortcut)| self.launcher_enabled[*index] && shortcut.name == "Terminal").map(|(index,_)| index)
            .ok_or_else(|| anyhow::anyhow!("Configure a Terminal shortcut to open this folder."))?;
        self.launch_independent(index,LaunchContext::Folder(&folder),&format!("Terminal — {}",folder.display()))
    }
    fn dispatch_browser_action(&mut self, action: native::BrowserAction) {
        let result = match action {
            native::BrowserAction::Open(path) => { self.open_file(path); Ok(()) }
            native::BrowserAction::OpenWith(path) => {
                let dialog = if self.launcher_enabled.iter().all(|enabled| *enabled) { OpenWithDialog::new(&path,&self.shortcuts) }
                    else { OpenWithDialog::with_enabled(&path,&self.shortcuts,&self.launcher_enabled) };
                match dialog.show() {
                    Some(selection) => {
                        if selection.remember { self.remember_association(&path,selection.id); }
                        self.open_with_application(path,selection.id)
                    }, None => Ok(()),
                }
            }
            native::BrowserAction::OpenTerminal(folder) => self.open_browser_terminal(folder),
            native::BrowserAction::Analyze(folder) => self.open_disk_usage(Some(folder)),
        };
        if let Err(error) = result { dialogs::error("Cannot open selection",&format!("{error:#}")); }
    }

    fn open_clock(&mut self) {
        let target = WindowTarget::Clock(self.clock_window);
        if self.window_info(target).is_some() { self.focus_window(target); return; }
        let mut window = ClockWindow::new(Rc::clone(&self.time_choices), chrono::Local::now().naive_local(), &self.preferences.panel);
        Self::constrain_tool_window(&mut window, self.desktop_rect().size());
        self.clock_window = self.add_window(window);
        self.track_window(WindowTarget::Clock(self.clock_window));
    }

    fn open_calendar(&mut self) {
        let target = WindowTarget::Calendar(self.calendar_window);
        if self.window_info(target).is_some() { self.focus_window(target); return; }
        let mut window = CalendarWindow::new(Rc::clone(&self.time_choices), chrono::Local::now().date_naive());
        Self::constrain_tool_window(&mut window, self.desktop_rect().size());
        self.calendar_window = self.add_window(window);
        self.track_window(WindowTarget::Calendar(self.calendar_window));
    }

    fn tool_windows(&self) -> [WindowTarget; 3] {
        [WindowTarget::Clock(self.clock_window), WindowTarget::Calendar(self.calendar_window), WindowTarget::DiskUsage(self.disk_usage_window)]
    }
    fn constrain_tool_window(window: &mut Window, available: Size) {
        window.set_size_bounds(1, 1, available.width.clamp(1, u16::MAX.into()) as u16,
            available.height.clamp(1, u16::MAX.into()) as u16);
    }

    fn refresh_time_windows(&mut self) -> bool {
        let now = chrono::Local::now().naive_local();
        let panel = self.preferences.panel.clone();
        let clock = self.clock_window;
        let calendar = self.calendar_window;
        let clock_changed = self.window_mut(clock).filter(|w| w.is_visible()).is_some_and(|w| w.refresh(now, &panel));
        let calendar_changed = self.window_mut(calendar).filter(|w| w.is_visible()).is_some_and(|w| w.refresh(now.date()));
        clock_changed || calendar_changed
    }

    fn open_game(&mut self, kind: GameKind) {
        if let Some(handle) = self.game_windows.get(&kind).copied() { self.reveal_workspace(WindowTarget::Game(handle)); }
        if let Some(handle) = self.game_windows.get(&kind).copied()
            && let Some(window) = self.window_mut(handle)
            && !window.is_closing() {
            window.set_visible(true);
            window.request_focus();
            return;
        }
        match GameWindow::new(kind) {
            Ok(mut window) => {
                window.constrain_to(self.desktop_rect().size());
                let handle = self.add_window(window);
                self.game_windows.insert(kind, handle);
                self.track_window(WindowTarget::Game(handle));
            }
            Err(error) => dialogs::error(&format!("Cannot open {}", kind.name()), &format!("{error:#}")),
        }
    }

    fn launch_application(&mut self, id: AppId) {
        if self.pending_desktop.is_some() { return; }
        match id {
            AppId::External(index) => {
                let shortcut = self.shortcuts[index].clone();
                self.launch_external(index, shortcut.command, shortcut.args);
            }
            AppId::DesktopClock => self.open_clock(),
            AppId::Calendar => self.open_calendar(),
            AppId::ImageViewer => self.open_image(None),
            AppId::FileTransfer => if let Err(error) = self.open_file_transfer() { dialogs::error("Cannot open File Transfer",&format!("{error:#}")); },
            AppId::FileBrowser => self.open_browser(),
            AppId::DiskUsage => if let Err(error) = self.open_disk_usage(None) { dialogs::error("Cannot open Disk Usage", &format!("{error:#}")); },
            AppId::MusicPlayer => self.open_music(None),
            AppId::AiChat => self.open_ai_chat(),
            AppId::Kanban => self.open_kanban(None),
            AppId::AsciiPaint => self.open_paint(None),
            AppId::PdfReader => self.open_pdf(None),
            AppId::Game(kind) => self.open_game(kind),
        }
    }

    fn update_visibility_caption(&mut self, index: usize) {
        if let (Some(menu), Some(item)) = (self.app_menues.get(index).copied(), self.visibility_items.get(index).copied())
            && let Some(item) = self.menuitem_mut(menu, item) { item.set_caption("Hide"); }
    }
    fn launch_external(&mut self, index: usize, command: String, args: Vec<String>) {
        if let Some(handle) = self.app_windows.get(&index).copied() { self.reveal_workspace(WindowTarget::Terminal(handle)); }
        if let Some(handle) = self.app_windows.get(&index).copied()
            && let Some(window) = self.window_mut(handle)
            && !window.is_closing() {
            window.set_visible(true);
            window.request_focus();
            self.update_visibility_caption(index);
            return;
        }
        if let Err(error) = self.create_window(index, command, args) {
            dialogs::error("Unable to launch application", &format!("{error:#}"));
        } else { self.update_visibility_caption(index); }
    }

    pub fn create_window(
        &mut self,
        index: usize,
        command: String,
        args: Vec<String>,
    ) -> anyhow::Result<()> {
        let app_name = self.shortcuts[index].name.clone();
        let window = self.shortcuts[index].window.clone();
        let terminal = self.shortcuts[index].terminal.clone();

        let window = if self.shortcuts[index].working_directory.is_none() {
            TuiWindow::new(&app_name,command,args,window,terminal,&self.preferences.terminal)?
        } else { TuiWindow::new_with_context_and_directory(
            &app_name,
            command,
            args,
            window,
            terminal,
            &self.preferences.terminal,
            LaunchContext::Default,
            self.shortcuts[index].working_directory.as_deref(),
        )? };

        let win_handle = self.add_window(window);
        self.app_windows.insert(index, win_handle);
        self.remember_terminal(win_handle,index,LaunchContext::Default,None);
        self.track_window(WindowTarget::Terminal(win_handle));

        Ok(())
    }
}

impl OnPaint for MyDesktop {
    fn on_paint(&self, surface: &mut Surface, theme: &Theme) {
        surface.clear(theme.desktop.character);
        let text = self.preferences.ascii_background.text();
        let width = text.lines().map(str::len).max().unwrap_or(0);
        let height = text.lines().count();
        let size = surface.size();
        let x = (i64::from(size.width) - width as i64).div_euclid(2) as i32;
        let y = (i64::from(size.height) - height as i64).div_euclid(2) as i32;
        let color = CharAttribute::with_color(theme.desktop.character.foreground, theme.desktop.character.background);
        for (row, line) in text.lines().enumerate() {
            surface.write_ascii(x, y + row as i32, line.as_bytes(), color, false);
        }
        if self.preferences.desk_cat_enabled && !self.terminal_locked {
            self.desk_cat.paint(surface, theme);
        }
    }
}
impl OnResize for MyDesktop {
    fn on_resize(&mut self, _old_size: Size, _new_size: Size) {
        let area = self.desktop_rect();
        self.desk_cat.resize(area);
        let available = area.size();
        for target in self.tool_windows() {
            if let Some(window) = self.target_base_mut(target) { Self::constrain_tool_window(window, available); }
        }
        let handle = self.transfer_window; if let Some(window) = self.window_mut(handle) { window.constrain_to(available); }
        let handle = self.ai_window; if let Some(window) = self.window_mut(handle) { window.constrain_to(available); }
        for handle in self.kanban_windows.clone() { if let Some(window) = self.window_mut(handle) { window.constrain_to(available); } }
        let paint = self.paint_window;
        if let Some(window) = self.window_mut(paint) { window.constrain_to(available); }
        for handle in self.game_windows.values().copied().collect::<Vec<_>>() {
            if let Some(window) = self.window_mut(handle) { window.constrain_to(available); }
        }
        self.fit_workspace_windows();
        if !self.terminal_locked && let Some(method) = self.arrange_method { self.arrange_workspace(method); }
        if !self.terminal_locked && !self.panel_items.clock.is_none() {
            self.panel_items.request_layout(self.appbar());
        }
    }
}

impl DesktopEvents for MyDesktop {
    fn on_wallpaper_pressed(&mut self, event: MouseEventData) -> EventProcessStatus {
        if event.button == MouseButton::Left && event.modifier == KeyModifier::None
            && self.toss_yarn(Some(Point::new(event.x, event.y))) {
            EventProcessStatus::Processed
        } else {
            EventProcessStatus::Ignored
        }
    }

    fn on_preview_key_pressed(&mut self, key: Key, _: char) -> EventProcessStatus {
        if self.saving_exit || self.exit_waiting || self.exit_saved { return EventProcessStatus::Processed; }
        if self.pending_desktop.is_some() { return EventProcessStatus::Ignored; }
        if self.terminal_locked { return EventProcessStatus::Ignored; }
        if key == self.preferences.workflow.palette_shortcut.key() {
            self.show_palette();
            return EventProcessStatus::Processed;
        }
        if key.value() == key!("Ctrl+F")
            && let Some(WindowTarget::Browser(handle)) = self.active_target()
            && let Some(browser) = self.window_mut(handle) {
            return browser.find_shortcut();
        }
        EventProcessStatus::Ignored
    }
    fn on_start(&mut self) {
        let area = self.desktop_rect();
        self.desk_cat.resize(area);
        let shortcuts = self.shortcuts.clone();
        self.panel_items = PanelItems::new(self.appbar());
        let mut desktop_menu = Menu::new();

        desktop_menu.add(Command::new("Help", Key::None, Commands::Help));
        desktop_menu.add(Command::new("Command palette...", Key::None, Commands::Palette));
        desktop_menu.add(Command::new("New terminal", Key::None, Commands::NewTerminal));
        desktop_menu.add(Command::new("Preference", Key::None, Commands::Preference));
        desktop_menu.add(Command::new("Desktop shortcut...", Key::None, Commands::ConfigureShortcut));
        desktop_menu.add(Command::new("Launchers...", Key::None, Commands::LauncherManager));
        desktop_menu.add(Command::new("Diagnostics...", Key::None, Commands::Diagnostics));
        desktop_menu.add(Command::new("Activity...", Key::None, Commands::Activity));
        desktop_menu.add(Command::new("Restore saved workspace...", Key::None, Commands::RestoreSession));
        let mut workspaces = Menu::new();
        for (label,command) in [("Workspace 1",Commands::Workspace1),("Workspace 2",Commands::Workspace2),("Workspace 3",Commands::Workspace3),("Workspace 4",Commands::Workspace4)] {
            workspaces.add(Command::new(label,Key::None,command));
        }
        desktop_menu.add(menu::SubMenu::new("Workspaces",workspaces));
        desktop_menu.add(menu::Separator::new());
        desktop_menu.add(Command::new(
            "Terminal Lock",
            Key::None,
            Commands::TerminalLock,
        ));
        desktop_menu.add(Command::new("Screen Lock", Key::None, Commands::ScreenLock));
        desktop_menu.add(Command::new("Shutdown", Key::None, Commands::Shutdown));
        desktop_menu.add(Command::new("Restart", Key::None, Commands::Restart));
        desktop_menu.add(menu::Separator::new());
        desktop_menu.add(Command::new("Exit", Key::None, Commands::Exit));

        let desktop_menu_button =
            self.appbar()
                .add(MenuButton::new("Desktop", desktop_menu, 1, Side::Left));

        let apps = catalog::applications(&shortcuts);
        let mut application_menu = Menu::new();
        for category in catalog::categories(&apps) {
            let mut submenu = Menu::new();
            let entries: Vec<_> = apps.iter().filter(|app| app.category == category).collect();
            if entries.is_empty() {
                let mut empty = Command::new("No apps yet", Key::None, Commands::None);
                empty.set_enabled(false);
                submenu.add(empty);
            }
            for app in entries {
                let item = submenu.add(Command::new(&app.name.replace('&', "&&"), Key::None, Commands::LaunchApplication));
                self.application_commands.push((item, app.id));
            }
            application_menu.add(menu::SubMenu::new(&category.replace('&', "&&"), submenu));
        }
        application_menu.add(menu::Separator::new());
        let mut background = Command::new("Background windows", Key::None, Commands::BackgroundWindows);
        background.set_enabled(false);
        self.background_entry = application_menu.add(background);
        self.application_root = self.register_menu(application_menu);
        let root = self.application_root;
        self.application_menu = self.appbar().add(MenuButton::with_handle("Application", root, 2, Side::Left));

        let mut tilling_menu = Menu::new();

        tilling_menu.add(SingleChoice::new(
            "No arrangement",
            Key::None,
            Commands::NoArrange,
            true,
        ));
        tilling_menu.add(SingleChoice::new(
            "Cascade",
            Key::None,
            Commands::Cascade,
            false,
        ));
        tilling_menu.add(SingleChoice::new(
            "Vertical",
            Key::None,
            Commands::Vertical,
            false,
        ));
        tilling_menu.add(SingleChoice::new(
            "Horizontal",
            Key::None,
            Commands::Horizontal,
            false,
        ));
        tilling_menu.add(SingleChoice::new("Grid", Key::None, Commands::Grid, false));

        let arrange_menu_button =
            self.appbar()
                .add(MenuButton::new("Tilling", tilling_menu, 3, Side::Left));

        let separator = self.appbar().add(appbar::Separator::new(4, Side::Left));

        let mut app_menues = vec![Handle::<Menu>::None; shortcuts.len()];
        for (index, shortcut) in shortcuts.iter().enumerate() {
            let mut menu = Menu::new();

            self.visibility_items[index] = menu.add(Command::new(
                "Hide",
                Key::None,
                Commands::AppVisibilityToggle,
            ));
            menu.add(Command::new("Start", Key::None, Commands::OpenApp));
            menu.add(Command::new("Close", Key::None, Commands::CloseApp));

            if !shortcut.taskbar.additional_commands.is_empty() {
                menu.add(menu::Separator::new());
            }

            for command in &shortcut.taskbar.additional_commands {
                let item = menu.add(Command::new(&command.name.replace('&', "&&"), Key::None, Commands::AppCommand));
                self.additional_commands.push((item, index, command.command.clone(), command.args.clone()));
            }

            app_menues[index] = self.register_menu(menu);
        }
        self.apps_menu = self.register_menu(Menu::new());
        self.background_menu = self.register_menu(Menu::new());
        let apps = self.apps_menu;
        self.apps_button = self.appbar().add(MenuButton::with_handle("Apps", apps, 5, Side::Left));

        self.desktop_menu = desktop_menu_button;
        self.arrange_menu = arrange_menu_button;
        self.separator = separator;
        self.app_menues = app_menues;
        self.sync_taskbar();
        self.refresh_panel();

        let timer = self.timer().expect("Failed to get timer");
        timer.start(Duration::from_millis(100));
        if let Some(warning) = self.startup_warning.take() {
            dialogs::error("Preferences warning", &warning);
        }
        self.start_session_io();
    }

    fn on_update_window_count(&mut self, _count: usize) {
        if self.terminal_locked {
            return;
        }
        let m = self.arrange_method;

        if let Some(method) = m {
            self.arrange_workspace(method);
        }
    }

    fn on_close(&mut self) -> ActionRequest {
        // Escape can arrive separately as the prefix of an Alt key sequence.
        // Leave application shutdown to the explicit Desktop > Exit command.
        ActionRequest::Deny
    }
}

impl AppBarEvents for MyDesktop {
    fn on_button_click(&mut self, button: Handle<appbar::Button>) {
        if self.terminal_locked || self.saving_exit || self.exit_waiting || self.exit_saved { return; }
        if self.appbar().get(button).is_none_or(|item| item.caption().is_empty()) { return; }
        if button == self.panel_items.clock { self.launch_application(AppId::DesktopClock); }
        if button == self.panel_items.date { self.launch_application(AppId::Calendar); }
    }

    fn on_update(&self, app_bar: &mut AppBar) {
        if self.terminal_locked {
            return;
        }
        let content = self.panel_content();
        self.panel_items.update(app_bar, &content, true);
        app_bar.show(self.desktop_menu);
        app_bar.show(self.application_menu);
        app_bar.show(self.arrange_menu);
        app_bar.show(self.separator);

        if content.grouped_apps {
            app_bar.show(self.apps_button);
        } else {
            for task in self.window_tasks.iter().filter(|task| task.info.visible) { app_bar.show(task.button); }
        }
    }
}

impl MenuEvents for MyDesktop {
    fn on_menu_open(&self, menu: &mut Menu) {
        if self.terminal_locked { return; }
        if let Some(task) = self.window_tasks.iter().find(|task| menu.get(task.focus).is_some()) {
            match task.info.target {
                WindowTarget::Terminal(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Clock(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Calendar(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::DiskUsage(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Transfer(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Browser(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Image(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Music(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::AiChat(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Kanban(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Paint(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Pdf(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Game(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
                WindowTarget::Help(handle) => Window::update_control(handle, |window| { window.request_focus(); }),
            }
        }
    }

    fn on_command(&mut self, menu: Handle<Menu>, item: Handle<Command>, command: Commands) {
        if self.pending_desktop.is_some() { return; }
        if self.terminal_locked || self.saving_exit || self.exit_waiting || self.exit_saved {
            return;
        }
        match command {
            Commands::Palette => self.show_palette(),
            Commands::NewTerminal => self.new_terminal(),
            Commands::ConfigureShortcut => self.configure_shortcut(),
            Commands::LauncherManager => self.manage_launchers(),
            Commands::Diagnostics => self.show_diagnostics(),
            Commands::Activity => self.show_activity(),
            Commands::RestoreSession => self.offer_restore(),
            Commands::Workspace1 => self.switch_workspace(0),
            Commands::Workspace2 => self.switch_workspace(1),
            Commands::Workspace3 => self.switch_workspace(2),
            Commands::Workspace4 => self.switch_workspace(3),
            Commands::LaunchApplication => {
                if let Some(id) = self.application_commands.iter().find(|entry| entry.0 == item).map(|entry| entry.1) {
                    self.launch_application(id);
                }
            }
            Commands::SelectWindow => {
                if let Some(target) = self.window_selectors.iter().find(|entry| entry.0 == item).map(|entry| entry.1) {
                    let actions = self.window_tasks.iter().find(|task| task.info.target == target && task.info.visible).map(|task| task.menu);
                    self.focus_window(target);
                    if let Some(menu) = actions { self.show_menu(menu, 0, 1, None); }
                }
            }
            Commands::BackgroundWindows => self.show_menu(self.background_menu, 10, 1, None),
            Commands::FocusWindow | Commands::HideWindow | Commands::CloseWindow | Commands::WindowCommands => {
                if let Some(info) = self.window_tasks.iter().find(|task| task.menu == menu &&
                    (task.focus == item || task.hide == item || task.close == item || task.commands == Some(item))).map(|task| task.info.clone()) {
                    match command {
                        Commands::FocusWindow => self.focus_window(info.target),
                        Commands::HideWindow => self.hide_window(info.target),
                        Commands::CloseWindow => self.close_window(info.target),
                        Commands::WindowCommands => if let Some(index) = info.shortcut { self.show_menu(self.app_menues[index], 0, 1, None); },
                        _ => {}
                    }
                }
            }
            Commands::Help => {
                let handle = self.add_window(help_window());
                self.help_windows.push(handle);
                self.track_window(WindowTarget::Help(handle));
                if let Some(window) = self.window_mut(handle) {
                    window.focus_categories();
                }
            }
            Commands::Preference => {
                if let Some(preferences) =
                    PreferencesDialog::new(&self.preferences, self.settings_path.clone()).show()
                {
                    self.apply_preferences(preferences);
                }
            }
            Commands::ScreenLock => self.request_system_action(SystemAction::Lock),
            Commands::TerminalLock => self.lock_terminal(),
            Commands::Shutdown => self.request_system_action(SystemAction::Shutdown),
            Commands::Restart => self.request_system_action(SystemAction::Restart),
            Commands::Exit => { self.guard_desktop(DesktopIntent::Exit); return; }
            Commands::OpenApp
            | Commands::CloseApp
            | Commands::AppVisibilityToggle
            | Commands::AppCommand => {
                let Some(index) = self.app_menues.iter().position(|handle| *handle == menu) else { return; };
                let handle = self.app_windows.get(&index).copied().unwrap_or(Handle::None);
                match command {
                    Commands::OpenApp => self.launch_application(AppId::External(index)),
                    Commands::CloseApp => {
                        if let Some(window) = self.window_mut(handle) { window.close_command(); }
                        self.app_windows.remove(&index);
                    }
                    Commands::AppVisibilityToggle => {
                        let visible = self.windowt(handle).is_some_and(|window| window.is_visible());
                        if visible { self.hide_window(WindowTarget::Terminal(handle)); } else { self.focus_window(WindowTarget::Terminal(handle)); }
                        if let Some(item) = self.menuitem_mut(menu,item) { item.set_caption(if visible { "Show" } else { "Hide" }); }
                    }
                    Commands::AppCommand => {
                        // Command handles, rather than captions, select additional commands.
                        let extra = self.additional_commands.iter().find(|entry| entry.0 == item).cloned();
                        if let Some((_, _, command, args)) = extra {
                            let shortcut = self.shortcuts[index].clone();
                            let extra_name = shortcut.taskbar.additional_commands.iter().find(|extra| extra.command == command && extra.args == args).map(|extra| extra.name.clone());
                            match TuiWindow::new_with_context_and_directory(&shortcut.name, command, args, shortcut.window, shortcut.terminal, &self.preferences.terminal,LaunchContext::Default,shortcut.working_directory.as_deref()) {
                                Ok(window) => { let handle = self.add_window(window); self.document_windows.push(handle); self.remember_terminal(handle,index,LaunchContext::Default,extra_name); self.track_window(WindowTarget::Terminal(handle)); }
                                Err(error) => dialogs::error("Unable to launch command", &format!("{error:#}")),
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.sync_taskbar();
        self.refresh_panel();
    }

    fn on_select(&mut self, _menu: Handle<Menu>, _item: Handle<SingleChoice>, command: Commands) {
        if self.terminal_locked || self.pending_desktop.is_some() {
            return;
        }
        match command {
            Commands::NoArrange => self.arrange_method = None,
            Commands::Cascade => self.arrange_method = Some(desktop::ArrangeWindowsMethod::Cascade),
            Commands::Vertical => {
                self.arrange_method = Some(desktop::ArrangeWindowsMethod::Vertical)
            }
            Commands::Horizontal => {
                self.arrange_method = Some(desktop::ArrangeWindowsMethod::Horizontal)
            }
            Commands::Grid => self.arrange_method = Some(desktop::ArrangeWindowsMethod::Grid),
            _ => {}
        }
        let m = self.arrange_method;

        if let Some(method) = m {
            self.arrange_workspace(method);
        }
    }
}

impl TimerEvents for MyDesktop {
    fn on_update(&mut self, _: u64) -> EventProcessStatus {
        if self.terminal_locked {
            return EventProcessStatus::Ignored;
        }
        self.poll_desktop_guard();
        self.poll_session_io();
        if self.saving_exit || self.exit_waiting || self.exit_saved { return EventProcessStatus::Processed; }
        if self.pending_desktop.is_none() {
            for handle in self.kanban_windows.clone() {
                let action = self.window_mut(handle).and_then(KanbanWindow::take_action);
                match action { Some(KanbanAction::New) => self.open_kanban(None),Some(KanbanAction::Open(path)) => self.open_kanban(Some(path)),None => {} }
            }
        }
        let boards = std::mem::take(&mut self.kanban_windows);
        self.kanban_windows = boards.into_iter().filter(|handle| self.windowt(*handle).is_some()).collect();
        if self.pending_desktop.is_none() {
            let handle = self.browser_window;
            let action = self.window_mut(handle).and_then(BrowserWindow::take_action);
            if let Some(action) = action { self.dispatch_browser_action(action); }
            let handle = self.disk_usage_window;
            if let Some(target) = self.window_mut(handle).and_then(DiskUsageWindow::take_reveal) {
                self.show_browser(Some(target));
            }
        }
        let documents = std::mem::take(&mut self.document_windows);
        self.document_windows = documents.into_iter().filter(|handle| self.windowt(*handle).is_some()).collect();
        let settings = &self.preferences.panel;
        self.status.poll(
            Instant::now(),
            settings.enabled
                && (settings.show_network
                    || settings.show_battery
                    || settings.show_cpu
                    || settings.show_ram
                    || settings.show_disk
                    || settings.show_network_usage),
        );
        let mut changed = self.sync_taskbar();
        changed |= self.refresh_time_windows();
        changed |= self.refresh_panel();
        if let Some(error) = self.time_choices.save_error() {
            dialogs::error("Clock and calendar choices were not saved", &format!("{error:#}"));
            changed = true;
        }
        if self.preferences.desk_cat_enabled { changed |= self.desk_cat.advance(Instant::now()); }
        if let Some((action, result)) = self.system_actions.poll() {
            changed = true;
            if let Err(error) = result {
                dialogs::error(action.label(), &error);
            }
        }

        if changed {
            EventProcessStatus::Processed
        } else {
            EventProcessStatus::Ignored
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::preferences::Rgb;
    use crate::test_support::{TestDir, UI_LOCK};
    use virtual_terminal::{Input, Output};
    #[test]
    fn disk_usage_is_a_single_system_window_across_browser_palette_lock_and_restore() {
        use std::os::unix::ffi::OsStrExt;
        let _lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let path = dir.path().join(std::ffi::OsStr::from_bytes(b"opaque \xff"));
        std::fs::create_dir(&path).unwrap();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("preferences.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(120,36,"Key.TypeText('Launch: Disk Usage')\nKey.Pressed(Enter)\nKey.Pressed(Escape)\nKey.Pressed(Escape)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.dispatch_browser_action(native::BrowserAction::Analyze(dir.path().to_owned()));
        assert_eq!(desktop.window_order.len(), 1);
        let target = desktop.window_order[0];
        assert_eq!(desktop.window_info(target).unwrap().caption, "Disk Usage");
        assert!(desktop.window_tasks.iter().any(|task| task.info.target == target && task.info.visible));
        desktop.hide_window(target);
        let locked = desktop.hide_for_terminal_lock();
        desktop.restore_after_terminal_unlock(locked);
        assert!(!desktop.window_info(target).unwrap().visible);
        let command = desktop.application_commands.iter().find(|(_, id)| *id == AppId::DiskUsage).unwrap().0;
        MenuEvents::on_command(&mut desktop, Handle::None, command, Commands::LaunchApplication);
        assert!(desktop.window_info(target).unwrap().visible);
        desktop.move_to_workspace(target, 1);
        desktop.show_palette();
        assert_eq!(desktop.active_workspace, 1);
        assert!(desktop.window_info(target).unwrap().visible);
        let locked = desktop.hide_for_terminal_lock();
        assert!(!desktop.window_info(target).unwrap().visible);
        desktop.restore_after_terminal_unlock(locked);
        assert!(desktop.window_info(target).unwrap().visible);
        desktop.dispatch_browser_action(native::BrowserAction::Analyze(path.clone()));
        assert_eq!(desktop.window_order, [target]);
        desktop.open_clock();
        desktop.arrange_workspace(desktop::ArrangeWindowsMethod::Vertical);
        desktop.show_palette();
        let window = desktop.target_base(target).unwrap();
        assert_eq!(window.size().width, desktop.desktop_rect().width()/2);
        desktop.hide_window(target);
        let saved = desktop.session_snapshot().windows.remove(0);
        assert_eq!(saved.workspace, 1);
        assert!(saved.hidden);
        assert_eq!(saved.launch, SavedLaunch::Native { app: "disk_usage".into(), path: Some(session::SavedPath::new(&path)) });
        assert!(desktop.restore_window(saved.clone()).is_err());
        desktop.close_window(target);
        assert!(desktop.window_info(target).is_none());
        let restored = desktop.restore_window(saved).unwrap();
        assert_ne!(restored, target);
        assert!(!desktop.window_info(restored).unwrap().visible);
        desktop.launch_application(AppId::DiskUsage);
        assert!(desktop.window_info(restored).unwrap().visible);
        desktop.close_window(restored);
        app.run();
    }

    #[test]
    fn clock_and_calendar_launch_across_menu_palette_workspaces_lock_and_restore() {
        let _lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("preferences.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80, 24, "Key.TypeText('Launch: Calendar')\nKey.Pressed(Enter)\nKey.Pressed(Escape)\nKey.Pressed(Escape)\nKey.Pressed(Escape)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        let command = desktop.application_commands.iter().find(|entry| entry.1 == AppId::DesktopClock).unwrap().0;
        MenuEvents::on_command(&mut desktop, Handle::None, command, Commands::LaunchApplication);
        desktop.show_palette();
        let clock = WindowTarget::Clock(desktop.clock_window);
        let calendar = WindowTarget::Calendar(desktop.calendar_window);
        assert!(desktop.window_info(clock).unwrap().visible);
        assert!(desktop.window_info(calendar).unwrap().visible);
        desktop.arrange_workspace(desktop::ArrangeWindowsMethod::Vertical);
        // AppCUI applies requested geometry on its next layout pass.
        desktop.show_palette();
        let clock_base = desktop.target_base(clock).unwrap();
        let calendar_base = desktop.target_base(calendar).unwrap();
        assert!(clock_base.position().x + clock_base.size().width as i32 <= calendar_base.position().x);
        desktop.hide_window(calendar);
        let lock = desktop.hide_for_terminal_lock();
        assert!(!desktop.window_info(clock).unwrap().visible);
        desktop.restore_after_terminal_unlock(lock);
        assert!(desktop.window_info(clock).unwrap().visible);
        assert!(!desktop.window_info(calendar).unwrap().visible);
        desktop.move_to_workspace(calendar, 1);
        desktop.launch_application(AppId::Calendar);
        assert_eq!(desktop.active_workspace, 1);
        assert!(desktop.window_info(calendar).unwrap().visible);
        assert!(!desktop.window_info(clock).unwrap().visible);
        desktop.launch_application(AppId::DesktopClock);
        assert_eq!(desktop.active_workspace, 0);
        assert_eq!(desktop.window_order, [clock, calendar]);
        let session = desktop.session_snapshot();
        assert_eq!(session.windows.len(), 2);
        for (target, saved, id) in [(clock, &session.windows[0], "desktop_clock"), (calendar, &session.windows[1], "calendar")] {
            assert!(matches!(&saved.launch, SavedLaunch::Native { app, path: None } if app == id));
            desktop.close_window(target);
            assert!(desktop.window_info(target).is_none());
            // Restore geometry captured on a much larger terminal.
            let mut saved = saved.clone();
            saved.x = 100;
            saved.y = 50;
            let restored = desktop.restore_window(saved).unwrap();
            assert_ne!(restored, target);
            assert!(desktop.window_info(restored).is_some());
            desktop.show_palette();
            let area = desktop.desktop_rect();
            let window = desktop.target_base(restored).unwrap();
            assert!(window.position().x + window.size().width as i32 <= area.right() + 1);
            assert!(window.position().y + window.size().height as i32 <= area.bottom() + 1);
        }
        app.run();
    }

    #[test]
    fn file_transfer_launch_reuses_and_restores_a_disconnected_utility_window() {
        let _lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("preferences.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        let command = desktop.application_commands.iter().find(|entry| entry.1 == AppId::FileTransfer).unwrap().0;
        MenuEvents::on_command(&mut desktop,Handle::None,command,Commands::LaunchApplication);
        let handle = desktop.transfer_window;
        let target = WindowTarget::Transfer(handle);
        desktop.move_to_workspace(target,1); desktop.hide_window(target);
        desktop.launch_application(AppId::FileTransfer);
        assert_eq!(desktop.transfer_window,handle); assert!(desktop.windowt(handle).unwrap().is_visible());
        assert_eq!(desktop.active_workspace,1);
        let before = desktop.hide_for_terminal_lock(); assert!(!desktop.windowt(handle).unwrap().is_visible());
        desktop.restore_after_terminal_unlock(before); assert!(desktop.windowt(handle).unwrap().is_visible());
        let session = desktop.session_snapshot();
        assert!(session.windows.iter().any(|w| matches!(&w.launch,SavedLaunch::Native {app,path:None} if app == "file_transfer")));
        desktop.close_window(target); assert!(desktop.window_info(target).is_none()); app.run();
    }

    #[test]
    fn ai_chat_tracks_singleton_workspaces_lock_and_session_without_relaunching_requests() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("preferences.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        let preferences = crate::config::ai::AiPreferences::default();
        let service = crate::runtime::ai::ChatService::new_at(dir.path().join("ai"),preferences.clone()).unwrap();
        let window = AiChatWindow::with_service(service,preferences).unwrap();
        let handle = desktop.add_window(window); desktop.ai_window = handle; desktop.track_window(WindowTarget::AiChat(handle));
        desktop.hide_window(WindowTarget::AiChat(handle)); desktop.launch_application(AppId::AiChat);
        assert_eq!(desktop.ai_window,handle); assert!(desktop.windowt(handle).unwrap().is_visible());
        assert!(desktop.window_tasks.iter().any(|task| task.info.target == WindowTarget::AiChat(handle)));
        desktop.move_to_workspace(WindowTarget::AiChat(handle),1); desktop.focus_window(WindowTarget::AiChat(handle));
        assert_eq!(desktop.active_workspace,1);
        let visibility = desktop.hide_for_terminal_lock(); assert!(!desktop.windowt(handle).unwrap().is_visible());
        desktop.restore_after_terminal_unlock(visibility); assert!(desktop.windowt(handle).unwrap().is_visible());
        let saved = desktop.session_snapshot();
        assert!(saved.windows.iter().any(|window| matches!(&window.launch,SavedLaunch::Native { app,path: None } if app == "ai_chat")));
        desktop.window_mut(handle).unwrap().shutdown(); app.run();
    }

    #[test]
    fn restored_documents_keep_the_original_launch_directory_after_launcher_changes() {
        let _lock = UI_LOCK.lock().unwrap(); let runtime = tokio::runtime::Runtime::new().unwrap(); let _entered = runtime.enter();
        let dir = TestDir::new(); let original_dir = dir.path().join("original folder"); let changed_dir = dir.path().join("new folder");
        std::fs::create_dir(&original_dir).unwrap(); std::fs::create_dir(&changed_dir).unwrap();
        let document = original_dir.join("文 file.txt"); std::fs::write(&document,"contents").unwrap();
        let capture = dir.path().join("capture"); let mut editor = catalog::with_starters(vec![]).remove(0);
        editor.name = "Text editor".into(); editor.id = Some("editor".into()); editor.command = "/bin/sh".into();
        editor.args = vec!["-c".into(),"printf '%s\\0' \"$PWD\" \"$@\" > \"$1\"; printf D; read answer".into(),"editor".into(),capture.to_string_lossy().into_owned()];
        editor.working_directory = Some(original_dir.clone());
        let mut desktop = MyDesktop::new(vec![editor],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.open_document(document.clone()).unwrap(); let first = desktop.document_windows[0]; pump_until(desktop.window_mut(first).unwrap(),'D');
        let snapshot = desktop.session_snapshot(); assert_eq!(snapshot.windows.len(),1);
        let state = dir.path().join("session.toml"); session::save(&state,&snapshot).unwrap();
        desktop.close_window(WindowTarget::Terminal(first)); desktop.shortcuts[0].working_directory = Some(changed_dir);
        let restored = desktop.restore_window(session::load(&state).unwrap().unwrap().windows.remove(0)).unwrap();
        let WindowTarget::Terminal(handle) = restored else { panic!("document terminal expected"); };
        pump_until(desktop.window_mut(handle).unwrap(),'D');
        let captured = std::fs::read(capture).unwrap(); let values = captured.split(|byte| *byte == 0).collect::<Vec<_>>();
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(values[0],original_dir.as_os_str().as_bytes()); assert_eq!(values[2],document.as_os_str().as_bytes());
        desktop.complete_desktop(DesktopIntent::Exit); app.run(); runtime.block_on(crate::runtime::processes::finish_shutdown());
    }
    #[test]
    fn pending_exit_hides_documents_and_rejects_new_launch_commands() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.open_paint(None); let paint = desktop.paint_window;
        desktop.session_loading = true;
        assert!(desktop.save_before_exit());
        assert!(!desktop.windowt(paint).unwrap().is_visible());
        assert!(!desktop.members.iter().find(|member| member.target == WindowTarget::Paint(paint)).unwrap().hidden);
        assert!(DesktopEvents::on_preview_key_pressed(&mut desktop,key!("Ctrl+Space").into(),'\0') == EventProcessStatus::Processed);
        MenuEvents::on_command(&mut desktop,Handle::None,Handle::None,Commands::NewTerminal);
        assert!(desktop.document_windows.is_empty());
        assert_eq!(desktop.window_order.len(),1);
        desktop.session_loading = false; desktop.exit_waiting = false;
        desktop.complete_desktop(DesktopIntent::Exit); app.run();
    }
    #[test]
    fn restoration_keeps_primary_launchers_directories_and_reports_missing_entries() {
        use crate::config::session::{SavedContext,SavedPath,SavedWindow};
        let _lock = UI_LOCK.lock().unwrap(); let runtime = tokio::runtime::Runtime::new().unwrap(); let _entered = runtime.enter();
        let dir = TestDir::new(); let mut shortcut = catalog::with_starters(vec![]).remove(0);
        shortcut.command = "/bin/sh".into(); shortcut.args = vec!["-c".into(),"printf T; read answer".into()]; shortcut.id = Some("stable-shell".into());
        let mut desktop = MyDesktop::new(vec![shortcut],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        let saved = SavedWindow { launch: SavedLaunch::External { launcher: "stable-shell".into(),primary: true,additional: None,bindings: None,context: SavedContext::Default,path: Some(SavedPath::new(dir.path())) },workspace: 2,hidden: false,x: 3,y: 2,width: 30,height: 8 };
        desktop.restore_workspace = 2;
        let target = desktop.restore_window(saved.clone()).unwrap();
        let WindowTarget::Terminal(handle) = target else { panic!("terminal expected"); };
        pump_until(desktop.window_mut(handle).unwrap(),'T');
        assert_eq!(desktop.app_windows[&0],handle); assert!(desktop.document_windows.is_empty());
        desktop.switch_workspace(2); assert!(desktop.windowt(handle).unwrap().is_visible());
        desktop.launch_application(AppId::External(0)); assert_eq!(desktop.app_windows[&0],handle);
        let snapshot = desktop.session_snapshot(); assert_eq!(snapshot.windows.len(),1);
        let SavedLaunch::External { launcher,primary,bindings: Some(bindings),.. } = &snapshot.windows[0].launch else { panic!("recorded launch metadata expected"); };
        assert_eq!(launcher,"stable-shell"); assert!(*primary); assert_eq!(bindings.directory.as_ref().unwrap().path(),dir.path());
        let missing = SavedWindow { launch: SavedLaunch::External { launcher: "removed".into(),primary: false,additional: None,bindings: None,context: SavedContext::Default,path: None },..saved };
        assert!(desktop.restore_window(missing).unwrap_err().to_string().contains("removed"));
        assert!(!desktop.windowt(handle).unwrap().is_closing());
        MenuEvents::on_command(&mut desktop,Handle::None,Handle::None,Commands::Exit); app.run(); runtime.block_on(crate::runtime::processes::finish_shutdown());
    }
    #[test]
    fn exit_waits_for_initial_session_read_and_preserves_a_declined_snapshot() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new(); let path = dir.path().join("session.toml");
        let saved = Session { windows: vec![crate::config::session::SavedWindow { launch: SavedLaunch::Native { app: "Snake".into(),path: None },workspace: 1,hidden: true,x: 0,y: 0,width: 30,height: 10 }],..Session::default() };
        session::save(&path,&saved).unwrap(); let before = std::fs::read(&path).unwrap();
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap();
        desktop.session_path = Some(path.clone()); DesktopEvents::on_start(&mut desktop);
        assert!(desktop.session_loading); assert!(desktop.save_before_exit()); assert!(desktop.exit_waiting);
        let deadline = std::time::Instant::now()+Duration::from_secs(2);
        while desktop.session_loading && std::time::Instant::now()<deadline { desktop.poll_session_io(); std::thread::yield_now(); }
        assert!(!desktop.session_loading); assert_eq!(std::fs::read(path).unwrap(),before);
        assert!(desktop.saved_session.is_some()); assert!(desktop.window_order.is_empty()); app.run();
    }
    #[test]
    fn workspaces_preserve_hidden_state_and_move_without_restarting_windows() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.open_game(GameKind::Snake); let snake = desktop.game_windows[&GameKind::Snake];
        desktop.open_game(GameKind::Puzzle2048); let puzzle = desktop.game_windows[&GameKind::Puzzle2048];
        desktop.hide_window(WindowTarget::Game(puzzle)); desktop.switch_workspace(1);
        assert!(!desktop.windowt(snake).unwrap().is_visible());
        desktop.open_game(GameKind::Minesweeper); let mines = desktop.game_windows[&GameKind::Minesweeper];
        desktop.switch_workspace(0);
        assert!(desktop.windowt(snake).unwrap().is_visible());
        assert!(!desktop.windowt(puzzle).unwrap().is_visible()); assert!(!desktop.windowt(mines).unwrap().is_visible());
        desktop.move_to_workspace(WindowTarget::Game(snake),2);
        assert!(!desktop.windowt(snake).unwrap().is_visible());
        desktop.focus_window(WindowTarget::Game(snake));
        assert_eq!(desktop.active_workspace,2); assert!(desktop.windowt(snake).unwrap().is_visible());
        let visibility = desktop.hide_for_terminal_lock(); desktop.restore_after_terminal_unlock(visibility);
        assert!(desktop.windowt(snake).unwrap().is_visible()); assert!(!desktop.windowt(puzzle).unwrap().is_visible());
        let session = desktop.session_snapshot(); assert_eq!(session.windows.len(),3);
        assert!(session.windows.iter().any(|window| window.workspace == 0 && window.hidden));
        assert!(session.windows.iter().any(|window| window.workspace == 2 && !window.hidden));
        MenuEvents::on_command(&mut desktop,Handle::None,Handle::None,Commands::Exit); app.run();
    }
    #[test]
    fn new_terminals_and_catalog_reload_keep_running_instances_and_stable_identity() {
        let _lock = UI_LOCK.lock().unwrap(); let runtime = tokio::runtime::Runtime::new().unwrap(); let _entered = runtime.enter();
        let dir = TestDir::new(); let mut shortcut = catalog::with_starters(vec![]).remove(0);
        shortcut.command = "/bin/sh".into(); shortcut.args = vec!["-c".into(),"printf T; read answer".into()];
        shortcut.id = Some("stable-terminal".into());
        let mut desktop = MyDesktop::new(vec![shortcut.clone()],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.launch_application(AppId::External(0)); let original = desktop.app_windows[&0]; pump_until(desktop.window_mut(original).unwrap(),'T');
        desktop.new_terminal(); desktop.new_terminal(); let independent = desktop.document_windows.clone(); assert_eq!(independent.len(),2);
        for handle in &independent { pump_until(desktop.window_mut(*handle).unwrap(),'T'); }
        let transient = independent[0];
        let window = desktop.window_mut(transient).unwrap();
        window.terminal_action(TerminalAction::CopyMode); TimerEvents::on_update(window,0);
        assert!(window.title().contains("Copy"));
        assert_eq!(desktop.window_info(WindowTarget::Terminal(transient)).unwrap().caption,"Terminal",
            "transient terminal status must not change palette/window identity");
        shortcut.name = "Renamed shell".into(); shortcut.command = "/missing/new-command".into();
        desktop.reload_launchers(vec![shortcut]);
        assert_eq!(desktop.app_windows[&0],original); assert!(!desktop.windowt(original).unwrap().is_closing());
        assert_eq!(desktop.shortcuts[0].name,"Renamed shell");
        desktop.reload_launchers(vec![]);
        assert!(!desktop.launcher_enabled[0]); assert!(!desktop.windowt(original).unwrap().is_closing());
        assert!(!desktop.application_commands.iter().any(|(_,id)| *id == AppId::External(0)));
        assert_eq!(desktop.session_snapshot().windows.len(),3);
        MenuEvents::on_command(&mut desktop,Handle::None,Handle::None,Commands::Exit); app.run(); runtime.block_on(crate::runtime::processes::finish_shutdown());
    }
    #[test]
    fn saved_file_associations_route_files_and_survive_settings_round_trip() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new(); let path = dir.path().join("picture.BIN");
        ::image::RgbaImage::from_pixel(2,2,::image::Rgba([1,2,3,255])).save_with_format(&path,::image::ImageFormat::Png).unwrap();
        let settings = dir.path().join("settings.toml");
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),settings.clone(),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.remember_association(&path,AppId::ImageViewer);
        assert_eq!(Preferences::load(&settings).0.workflow.file_associations.get("bin").map(String::as_str),Some("native:image"));
        assert_eq!(desktop.file_association(&path),Some(AppId::ImageViewer));
        desktop.open_file(path); assert!(desktop.windowt(desktop.image_window).is_some()); assert!(desktop.document_windows.is_empty());
        MenuEvents::on_command(&mut desktop,Handle::None,Handle::None,Commands::Exit); app.run();
    }
    #[test]
    fn browser_launches_bind_paths_set_child_directory_and_track_independent_windows() {
        use std::os::unix::ffi::{OsStrExt,OsStringExt};
        let _lock = UI_LOCK.lock().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap(); let _entered = runtime.enter();
        let dir = TestDir::new();
        let folder = dir.path().join(std::ffi::OsString::from_vec(["文 folder ".as_bytes(),b"\xff"].concat())); std::fs::create_dir(&folder).unwrap();
        let path = folder.join(std::ffi::OsString::from_vec(b"file \xff <FOLDER_PATH>".to_vec())); std::fs::write(&path,b"x").unwrap();
        let capture = dir.path().join("argv");
        let terminal_capture = dir.path().join("cwd");
        let mut shortcuts = catalog::with_starters(vec![]);
        shortcuts[0].command = "/bin/sh".into();
        shortcuts[0].args = vec!["-c".into(),"printf '%s' \"$PWD\" > \"$1\"; printf T; read answer".into(),"terminal".into(),terminal_capture.to_string_lossy().into_owned()];
        let mut chosen = shortcuts[0].clone(); chosen.name = "Image Viewer".into();
        chosen.args = vec!["-c".into(),"printf '%s\\0' \"$PWD\" \"$@\" > \"$1\"; printf A; read answer".into(),"chosen".into(),capture.to_string_lossy().into_owned(),"<FILE_PATH>".into(),"<FOLDER_PATH>".into()];
        let chosen_index = shortcuts.len();
        shortcuts.push(chosen);
        let mut desktop = MyDesktop::new(shortcuts,Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.launch_application(AppId::External(0)); let original = desktop.app_windows[&0];
        pump_until(desktop.window_mut(original).unwrap(),'T');
        desktop.open_with_application(path.clone(),AppId::External(chosen_index)).unwrap();
        desktop.open_with_application(path.clone(),AppId::External(chosen_index)).unwrap();
        let documents = desktop.document_windows.clone();
        assert_eq!(documents.len(),2);
        for handle in &documents { pump_until(desktop.window_mut(*handle).unwrap(),'A'); }
        let bytes = std::fs::read(&capture).unwrap();
        let values: Vec<_> = bytes.split(|byte| *byte == 0).collect();
        assert_eq!(values,vec![folder.as_os_str().as_bytes(),capture.as_os_str().as_bytes(),path.as_os_str().as_bytes(),folder.as_os_str().as_bytes(),b""]);
        desktop.open_browser_terminal(folder.clone()).unwrap(); desktop.open_browser_terminal(folder.clone()).unwrap();
        let terminals = desktop.document_windows[2..].to_vec();
        for handle in &terminals { pump_until(desktop.window_mut(*handle).unwrap(),'T'); }
        assert_eq!(std::fs::read(terminal_capture).unwrap(),folder.as_os_str().as_bytes());
        assert!(desktop.app_windows[&0] == original);
        desktop.sync_taskbar(); assert_eq!(desktop.window_tasks.len(),5);
        desktop.close_window(WindowTarget::Terminal(documents[0]));
        assert!(!desktop.windowt(documents[1]).unwrap().is_closing());
        assert!(!desktop.windowt(original).unwrap().is_closing());
        let visibility = desktop.hide_for_terminal_lock();
        for handle in &terminals { assert!(!desktop.windowt(*handle).unwrap().is_visible()); }
        desktop.restore_after_terminal_unlock(visibility);
        MenuEvents::on_command(&mut desktop,Handle::None,Handle::None,Commands::Exit);
        app.run(); runtime.block_on(crate::runtime::processes::finish_shutdown());
    }
    #[test]
    fn desk_cat_wallpaper_and_palette_tosses_share_the_scene_across_workspaces() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let preferences = Preferences { desk_cat_enabled: true, ..Preferences::default() };
        let theme = build_theme(&preferences.desktop);
        let mut desktop = MyDesktop::new(vec![], preferences, dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let script = "Key.TypeText('toss yarn')\nKey.Pressed(Enter)";
        let app = App::debug(80,24,script).app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        let yarn = |desktop: &MyDesktop| {
            let mut surface = Surface::new(80,24);
            OnPaint::on_paint(desktop, &mut surface, &theme);
            (1..24).find_map(|y| (0..80).find(|&x| surface.char(x,y).unwrap().code == '@').map(|x| Point::new(x,y)))
        };
        let click = MouseEventData { x: 45, y: 17, button: MouseButton::Left, modifier: KeyModifier::None };
        assert!(desktop.on_wallpaper_pressed(click) == EventProcessStatus::Processed);
        desktop.switch_workspace(3);
        for event in [MouseEventData { button: MouseButton::Right, ..click }, MouseEventData { modifier: KeyModifier::Shift, ..click }] {
            assert!(desktop.on_wallpaper_pressed(MouseEventData { x: 20, ..event }) == EventProcessStatus::Ignored);
        }
        assert_eq!(yarn(&desktop), Some(Point::new(45,17)));
        desktop.show_palette();
        assert_eq!(yarn(&desktop).unwrap().x, 79);
        app.run();
    }

    #[test]
    fn desk_cat_overlay_restores_custom_wallpaper_when_disabled_or_locked() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let preferences = Preferences {
            ascii_background: ("~".repeat(80) + "\n").repeat(24).try_into().unwrap(),
            ..Preferences::default()
        };
        let mut desktop = MyDesktop::new(vec![], preferences.clone(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        let mut surface = Surface::new(80,24);
        let theme = build_theme(&preferences.desktop);
        let picture = |desktop: &MyDesktop, surface: &mut Surface| {
            OnPaint::on_paint(desktop, surface, &theme);
            (0..24).map(|y| (0..80).map(|x| surface.char(x,y).unwrap().code).collect::<String>()).collect::<Vec<_>>()
        };
        let wallpaper = picture(&desktop, &mut surface);
        desktop.apply_preferences(Preferences { desk_cat_enabled: true, ..preferences.clone() });
        let scene = picture(&desktop, &mut surface);
        assert!(scene.iter().any(|row| row.contains("( o.o )")));
        assert_eq!(scene[0], wallpaper[0]);
        let lock = desktop.hide_for_terminal_lock();
        assert_eq!(picture(&desktop, &mut surface), wallpaper);
        desktop.restore_after_terminal_unlock(lock);
        assert_eq!(picture(&desktop, &mut surface), scene);
        desktop.apply_preferences(preferences);
        assert_eq!(picture(&desktop, &mut surface), wallpaper);
        app.run();
    }

    #[test]
    fn ascii_background_is_centered_clipped_and_repainted_with_the_palette() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let preferences = Preferences {
            ascii_background: "ABCDE\n F G \nHIJKL".to_owned().try_into().unwrap(),
            ..Preferences::default()
        };
        let mut desktop = MyDesktop::new(vec![], preferences, dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let mut theme = build_theme(&desktop.preferences.desktop);
        theme.desktop.character.foreground = Color::RGB(1, 2, 3);
        let row = |surface: &Surface, y| -> String {
            (0..surface.size().width).map(|x| surface.char(x as i32, y).unwrap().code).collect()
        };
        let mut surface = Surface::new(9, 7);
        OnPaint::on_paint(&desktop, &mut surface, &theme);
        assert_eq!(row(&surface, 2), "  ABCDE  ");
        assert_eq!(row(&surface, 3), "   F G   ");
        assert_eq!(row(&surface, 4), "  HIJKL  ");
        let cell = surface.char(2, 2).unwrap();
        assert_eq!(cell.foreground, Color::RGB(1, 2, 3));
        assert_eq!(cell.background, theme.desktop.character.background);
        let mut small = Surface::new(3, 1);
        OnPaint::on_paint(&desktop, &mut small, &theme);
        assert_eq!(row(&small, 0), "F G");
        OnPaint::on_paint(&desktop, &mut Surface::new(0, 0), &theme);
        desktop.preferences.ascii_background = Default::default();
        OnPaint::on_paint(&desktop, &mut surface, &theme);
        assert_eq!(row(&surface, 2), "         ");
    }

    #[test]
    fn paint_launcher_routes_projects_restores_singleton_and_preserves_lock_visibility() {
        let _lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.open_file(dir.path().join("drawing 文.ASCIIPAINT"));
        let paint = desktop.paint_window;
        assert!(desktop.windowt(paint).is_some()); assert!(desktop.document_windows.is_empty());
        desktop.hide_window(WindowTarget::Paint(paint));
        let visibility = desktop.hide_for_terminal_lock();
        desktop.restore_after_terminal_unlock(visibility);
        assert!(!desktop.window_info(WindowTarget::Paint(paint)).unwrap().visible);
        desktop.launch_application(AppId::AsciiPaint);
        assert_eq!(desktop.paint_window,paint);
        assert!(desktop.window_info(WindowTarget::Paint(paint)).unwrap().visible);
        let visibility = desktop.hide_for_terminal_lock();
        assert!(!desktop.window_info(WindowTarget::Paint(paint)).unwrap().visible);
        desktop.restore_after_terminal_unlock(visibility);
        assert!(desktop.window_info(WindowTarget::Paint(paint)).unwrap().visible);
        desktop.apply_preferences(Preferences::default());
        OnResize::on_resize(&mut desktop,Size::new(80,24),Size::new(20,10));
        assert!(desktop.windowt(paint).is_some());
        app.run();
    }
    #[test]
    fn deferred_paint_guard_keeps_other_windows_running_until_approval() {
        let _lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        struct RecordActions;
        impl SystemActionRunner for RecordActions { fn run(&self, _: SystemAction) -> Result<(),String> { Ok(()) } }
        let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(RecordActions));
        let _app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.open_paint(None); desktop.open_game(GameKind::Puzzle2048);
        let paint = desktop.paint_window;
        let game = desktop.game_windows[&GameKind::Puzzle2048];
        desktop.hide_window(WindowTarget::Paint(paint));
        desktop.guard_desktop(DesktopIntent::Power(SystemAction::Shutdown));
        assert!(desktop.pending_desktop.is_some());
        desktop.poll_desktop_guard();
        assert!(!desktop.system_actions.is_pending());
        assert!(!desktop.windowt(game).unwrap().is_closing());
        let visibility = desktop.hide_for_terminal_lock();
        assert!(matches!(TimerEvents::on_update(&mut desktop,0),EventProcessStatus::Ignored));
        desktop.restore_after_terminal_unlock(visibility);
        // A hidden clean document also defers approval until it becomes visible.
        assert!(desktop.pending_desktop.is_some());
        desktop.focus_window(WindowTarget::Paint(paint));
        let window = desktop.window_mut(paint).unwrap();
        TimerEvents::on_update(window,0);
        desktop.poll_desktop_guard();
        assert!(desktop.pending_desktop.is_none());
        assert!(desktop.system_actions.is_pending());
        assert!(!desktop.windowt(game).unwrap().is_closing());
    }
    #[test]
    fn canceled_paint_guard_aborts_exit_and_power_without_closing_other_apps() {
        let _lock = UI_LOCK.lock().unwrap();
        for intent in [DesktopIntent::Exit, DesktopIntent::Power(SystemAction::Shutdown), DesktopIntent::Power(SystemAction::Restart)] {
            let dir = TestDir::new();
            let text = dir.path().join("import.asc"); std::fs::write(&text,"art").unwrap();
            let mut desktop = MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoSystemActions));
            let _app = App::debug(80,24,"Key.Pressed(Escape)").app_bar().timers_count(32).build().unwrap();
            DesktopEvents::on_start(&mut desktop);
            desktop.open_paint(Some(text)); desktop.open_game(GameKind::Puzzle2048);
            let paint = desktop.paint_window; let game = desktop.game_windows[&GameKind::Puzzle2048];
            let deadline = Instant::now() + Duration::from_secs(5);
            while !desktop.windowt(paint).unwrap().title().contains('*') {
                TimerEvents::on_update(desktop.window_mut(paint).unwrap(),0);
                assert!(Instant::now() < deadline); std::thread::sleep(Duration::from_millis(1));
            }
            desktop.guard_desktop(intent);
            TimerEvents::on_update(desktop.window_mut(paint).unwrap(),0);
            desktop.poll_desktop_guard();
            assert!(desktop.pending_desktop.is_none()); assert!(!desktop.system_actions.is_pending());
            assert!(!desktop.windowt(game).unwrap().is_closing());
            assert!(!desktop.windowt(paint).unwrap().is_closing());
            assert!(desktop.windowt(paint).unwrap().title().contains('*'));
        }
    }
    #[test]
    fn audio_files_open_in_the_native_music_player_instead_of_the_editor() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _entered = runtime.enter();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        // A routing regression must not depend on an installed editor or open an interactive child.
        let editor = desktop.shortcuts.iter_mut().find(|shortcut| shortcut.name == "Text editor").unwrap();
        editor.command = "/bin/true".into();
        editor.args.clear();
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.open_file(dir.path().join("track 文.MP3"));
        let opened_music = desktop.windowt(desktop.music_window).is_some();
        let opened_editor = !desktop.document_windows.is_empty();
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        app.run();
        runtime.block_on(crate::runtime::processes::finish_shutdown());
        assert!(opened_music, "audio files should open Music Player");
        assert!(!opened_editor, "audio files should not open Text editor");
    }
    #[test]
    fn audio_file_associations_reuse_restore_and_reopen_the_music_window() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.launch_application(AppId::MusicPlayer);
        let player = desktop.music_window;
        let target = WindowTarget::Music(player);
        // Missing files exercise routing without opening an audio output device.
        for name in ["track 文.MP3", "another <FILE_PATH>.wAv", "lossless.FLAC", "recording.OgG"] {
            desktop.hide_window(target);
            desktop.open_file(dir.path().join(name));
            assert_eq!(desktop.music_window, player);
            assert!(desktop.document_windows.is_empty());
            let info = desktop.window_info(target).unwrap();
            assert!(info.visible);
            assert_eq!(info.caption, format!("Music Player — {name}"));
            desktop.sync_taskbar();
            assert_eq!(desktop.window_tasks.len(), 1);
        }
        desktop.hide_window(target);
        let visibility = desktop.hide_for_terminal_lock();
        desktop.restore_after_terminal_unlock(visibility);
        assert!(!desktop.window_info(target).unwrap().visible);
        desktop.launch_application(AppId::MusicPlayer);
        assert_eq!(desktop.music_window, player);
        assert_eq!(desktop.window_info(target).unwrap().caption, "Music Player — recording.OgG");
        desktop.close_window(target);
        desktop.sync_taskbar();
        assert!(desktop.window_tasks.is_empty());
        desktop.open_file(dir.path().join("reopened.wav"));
        assert_ne!(desktop.music_window, player);
        let reopened = WindowTarget::Music(desktop.music_window);
        assert_eq!(desktop.window_info(reopened).unwrap().caption, "Music Player — reopened.wav");
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        assert!(desktop.window_info(reopened).is_none());
        app.run();
    }
    #[test]
    fn pdf_documents_route_to_a_native_reader_and_follow_window_lifecycle() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let path = dir.path().join("document 文.PDF");
        std::fs::write(&path, crate::test_support::two_page_pdf()).unwrap();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.open_file(path.clone());
        let reader = desktop.pdf_window;
        assert!(desktop.windowt(reader).is_some());
        assert!(desktop.document_windows.is_empty());
        let target = WindowTarget::Pdf(reader);
        desktop.hide_window(target);
        let visibility = desktop.hide_for_terminal_lock();
        desktop.restore_after_terminal_unlock(visibility);
        assert!(!desktop.window_info(target).unwrap().visible);
        desktop.launch_application(AppId::PdfReader);
        assert_eq!(desktop.pdf_window, reader);
        let visibility = desktop.hide_for_terminal_lock();
        assert!(!desktop.window_info(target).unwrap().visible);
        desktop.restore_after_terminal_unlock(visibility);
        assert!(desktop.window_info(target).unwrap().visible);
        desktop.apply_preferences(Preferences::default());
        desktop.close_window(target);
        desktop.sync_taskbar();
        assert!(desktop.window_tasks.is_empty());
        desktop.open_file(path);
        assert_ne!(desktop.pdf_window, reader);
        let reopened = WindowTarget::Pdf(desktop.pdf_window);
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        assert!(desktop.window_info(reopened).is_none());
        app.run();
    }
    #[test]
    fn games_launch_restore_lock_and_close_as_independent_native_windows() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        for kind in catalog::GameKind::ALL {
            desktop.launch_application(AppId::Game(kind));
            assert_eq!(desktop.window_tasks.len(), 1);
            let info = desktop.window_tasks[0].info.clone();
            assert_eq!(info.caption, kind.name());
            assert!(info.visible && info.shortcut.is_none());
            desktop.hide_window(info.target);
            desktop.sync_taskbar();
            assert!(!desktop.window_info(info.target).unwrap().visible);
            let visibility = desktop.hide_for_terminal_lock();
            desktop.restore_after_terminal_unlock(visibility);
            assert!(!desktop.window_info(info.target).unwrap().visible);
            let command = desktop.application_commands.iter().find(|entry| entry.1 == AppId::Game(kind)).unwrap().0;
            MenuEvents::on_command(&mut desktop, Handle::None, command, Commands::LaunchApplication);
            assert_eq!(desktop.window_tasks.len(), 1);
            assert_eq!(desktop.window_tasks[0].info.target, info.target);
            assert!(desktop.window_info(info.target).unwrap().visible);
            let visibility = desktop.hide_for_terminal_lock();
            assert!(!desktop.window_info(info.target).unwrap().visible);
            desktop.restore_after_terminal_unlock(visibility);
            assert!(desktop.window_info(info.target).unwrap().visible);
            desktop.close_window(info.target);
            desktop.sync_taskbar();
            assert!(desktop.window_tasks.is_empty());
            desktop.launch_application(AppId::Game(kind));
            assert_ne!(desktop.window_tasks[0].info.target, info.target);
            let target = desktop.window_tasks[0].info.target;
            desktop.close_window(target);
            desktop.sync_taskbar();
        }
        for kind in catalog::GameKind::ALL { desktop.launch_application(AppId::Game(kind)); }
        assert_eq!(desktop.window_tasks.len(), 3);
        let targets = desktop.window_order.clone();
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        assert!(targets.into_iter().all(|target| desktop.window_info(target).is_none()));
        app.run();
    }
    #[test]
    fn panel_mouse_targets_track_time_date_and_padding_across_resize() {
        const CHILD: &str = "DESKTOP_TUI_PANEL_MOUSE_TEST";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ui::desktop::view::tests::panel_mouse_targets_track_time_date_and_padding_across_resize", "--nocapture"])
                .env(CHILD, "1").output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            let text = debug_screen_text(&output.stdout);
            let rows: Vec<_> = text.lines().filter(|line| line.starts_with("|  0 |")).collect();
            assert_eq!(rows.len(), 4);
            assert!(!rows[0].contains("Desktop Clock") && !rows[0].contains("Calendar"), "{}", rows[0]);
            for row in &rows[1..3] {
                assert!(row.contains("Desktop Clock") && !row.contains("Calendar"), "{row}");
            }
            assert!(rows[3].contains("Desktop Clock") && rows[3].contains("Calendar"), "{}", rows[3]);
            return;
        }
        let _lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let preferences = Preferences {
            panel: crate::config::preferences::PanelPreferences {
                show_network: false, show_battery: false, show_cpu: false, show_ram: false,
                show_disk: false, show_network_usage: false,
                date_format: crate::config::preferences::DateFormat::DayMonth, ..Default::default()
            },
            ..Default::default()
        };
        let desktop = MyDesktop::new(vec![], preferences, dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        // Only HH:MM fits at 46 columns. At 120 the date covers cells
        // 114..=118; separators and the trailing cell must stay passive.
        let script = "Resize(46,24)\nMouse.Click(45,0,left)\nResize(120,24)\nPaint('no window')\n\
            Resize(46,24)\nMouse.Click(44,0,left)\nResize(120,24)\nPaint('clock only')\n\
            Mouse.Click(112,0,left)\nMouse.Click(119,0,left)\nPaint('padding')\n\
            Mouse.Click(118,0,left)\nPaint('calendar')";
        App::debug(120,24,script).desktop(desktop).app_bar().timers_count(32).build().unwrap().run();
    }

    fn debug_screen_text(stdout: &[u8]) -> String {
        let raw = String::from_utf8_lossy(stdout);
        let mut text = String::new();
        let mut chars = raw.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' { for next in chars.by_ref() { if next.is_ascii_alphabetic() { break; } } }
            else { text.push(ch); }
        }
        text
    }

    #[test]
    fn narrow_overflow_keeps_hide_and_close_actions_reachable() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "ui::desktop::view::tests::resizing_regroups_and_restores_apps_with_panel_enabled_or_disabled", "--nocapture"])
            .env("DESKTOP_TUI_OVERFLOW_ACTIONS", "1").output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let text = debug_screen_text(&output.stdout);
        assert_eq!(text.matches("Hide (run in background)").count(), 2, "overflow must expose Hide for both panel states");
        assert!(text.contains("Close"));
    }
    #[test]
    fn large_window_lists_keep_registered_roots_and_all_selectors() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        let root = desktop.apps_menu;
        let entries: Vec<_> = (0..201).map(|index| WindowInfo { target: WindowTarget::Terminal(Handle::None), caption: format!("Document {index}"), visible: true, shortcut: None }).collect();
        desktop.rebuild_window_menu(root, &entries);
        assert!(desktop.menu_mut(root).is_some());
        assert_eq!(desktop.window_selectors.len(), 201);
        let first = desktop.window_selectors[0].0;
        desktop.window_selectors.clear();
        desktop.rebuild_window_menu(root, &entries);
        assert!(desktop.menu_mut(root).is_some());
        assert_eq!(desktop.window_selectors.len(), 201);
        assert!(desktop.window_selectors[0].0 != first);
        app.run();
    }
    #[test]
    fn taskbar_tracks_visible_native_windows_and_preserves_background_instances() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        assert!(desktop.window_tasks.is_empty(), "unopened starters must not occupy the taskbar");
        desktop.open_browser();
        desktop.sync_taskbar();
        let browser = desktop.browser_window;
        assert_eq!(desktop.window_tasks.len(), 1);
        let hide = desktop.window_tasks[0].hide;
        let menu = desktop.window_tasks[0].menu;
        let button = desktop.window_tasks[0].button;
        MenuEvents::on_command(&mut desktop, menu, hide, Commands::HideWindow);
        assert!(!desktop.window_tasks[0].info.visible);
        assert!(!desktop.window_mut(browser).unwrap().is_closing());
        assert_eq!(desktop.window_selectors.len(), 1);
        let restore = desktop.window_selectors[0].0;
        let background = desktop.background_menu;
        MenuEvents::on_command(&mut desktop, background, restore, Commands::SelectWindow);
        assert!(desktop.window_tasks[0].info.visible);
        assert!(desktop.browser_window == browser);
        let close = desktop.window_tasks[0].close;
        MenuEvents::on_command(&mut desktop, menu, close, Commands::CloseWindow);
        assert!(desktop.window_tasks.is_empty());
        assert!(desktop.appbar().get(button).is_none());
        assert!(desktop.menu_mut(menu).is_none());
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        app.run();
    }
    #[test]
    fn application_dispatch_restores_native_windows_and_mixed_lock_visibility() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _entered = runtime.enter();
        let dir = TestDir::new();
        let image = dir.path().join("image.png");
        ::image::RgbaImage::from_pixel(4, 6, ::image::Rgba([20,40,60,128])).save(&image).unwrap();
        let mut desktop = MyDesktop::new(vec![], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        assert_eq!(desktop.application_commands.len(), 18);
        let browser_command = desktop.application_commands.iter().find(|entry| entry.1 == AppId::FileBrowser).unwrap().0;
        MenuEvents::on_command(&mut desktop, Handle::None, browser_command, Commands::LaunchApplication);
        let browser = desktop.browser_window;
        desktop.window_mut(browser).unwrap().set_visible(false);
        MenuEvents::on_command(&mut desktop, Handle::None, browser_command, Commands::LaunchApplication);
        assert!(desktop.browser_window == browser);
        assert!(desktop.window_mut(browser).unwrap().is_visible());
        desktop.open_image(Some(image.clone()));
        let viewer = desktop.image_window;
        desktop.launch_application(AppId::ImageViewer);
        assert!(desktop.image_window == viewer);
        let music_command = desktop.application_commands.iter().find(|entry| entry.1 == AppId::MusicPlayer).unwrap().0;
        MenuEvents::on_command(&mut desktop, Handle::None, music_command, Commands::LaunchApplication);
        let music = desktop.music_window;
        desktop.hide_window(WindowTarget::Music(music));
        desktop.launch_application(AppId::MusicPlayer);
        assert!(desktop.music_window == music);
        assert!(desktop.window_mut(music).unwrap().is_visible());
        desktop.window_mut(viewer).unwrap().set_visible(false);
        let visibility = desktop.hide_for_terminal_lock();
        assert!(!desktop.window_mut(browser).unwrap().is_visible());
        assert!(!desktop.window_mut(viewer).unwrap().is_visible());
        assert!(!desktop.window_mut(music).unwrap().is_visible());
        let mut preferences = desktop.preferences.clone();
        preferences.desktop.surface = Rgb(1,2,3);
        desktop.apply_preferences(preferences);
        desktop.restore_after_terminal_unlock(visibility);
        assert!(desktop.window_mut(browser).unwrap().is_visible());
        assert!(!desktop.window_mut(viewer).unwrap().is_visible());
        assert!(desktop.window_mut(music).unwrap().is_visible());
        desktop.hide_window(WindowTarget::Music(music));
        let visibility = desktop.hide_for_terminal_lock();
        desktop.restore_after_terminal_unlock(visibility);
        assert!(!desktop.window_mut(music).unwrap().is_visible());
        desktop.focus_window(WindowTarget::Music(music));
        desktop.arrange_windows(desktop::ArrangeWindowsMethod::Grid);
        assert!(matches!(WindowEvents::on_cancel(desktop.window_mut(music).unwrap()), ActionRequest::Allow));
        desktop.launch_application(AppId::MusicPlayer);
        assert!(desktop.music_window != music);
        desktop.window_mut(viewer).unwrap().shutdown();
        desktop.open_image(Some(image));
        assert!(desktop.image_window != viewer);
        desktop.window_mut(browser).unwrap().shutdown();
        assert!(desktop.window_mut(browser).is_none_or(|window| window.is_closing()));
        desktop.open_browser();
        let new_browser = desktop.browser_window;
        let closing = desktop.window_mut(new_browser).map(|window| window.is_closing());
        assert!(new_browser != browser, "old: {browser:?}, new: {new_browser:?}, closing: {closing:?}");
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        app.run();
        runtime.block_on(crate::runtime::processes::finish_shutdown());
    }
    #[test]
    fn document_windows_preserve_existing_editor_and_pass_opaque_os_argument() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let _ui_lock = UI_LOCK.lock().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _entered = runtime.enter();
        let dir = TestDir::new();
        let mut name = "space 文 <FILE_PATH> ".as_bytes().to_vec();
        name.push(0xff);
        let path = dir.path().join(std::ffi::OsString::from_vec(name));
        std::fs::write(&path, b"document").unwrap();
        let capture = dir.path().join("argv");
        let mut editor: Shortcut = toml::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shortcuts/helix.toml"))).unwrap();
        editor.command = "/bin/sh".into();
        editor.args = vec!["-c".into(), "if [ $# -ge 2 ]; then printf '%s' \"$2\" > \"$1\"; fi; printf A; read answer".into(), "editor".into(), capture.to_string_lossy().into_owned()];
        let mut desktop = MyDesktop::new(vec![editor], Preferences::default(), dir.path().join("settings.toml"), None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Paint.Enable(false)").app_bar().timers_count(32).build().unwrap();
        DesktopEvents::on_start(&mut desktop);
        desktop.launch_application(AppId::External(0));
        let original = desktop.app_windows[&0];
        pump_until(desktop.window_mut(original).unwrap(), 'A');
        desktop.window_mut(original).unwrap().set_visible(false);
        desktop.launch_application(AppId::External(0));
        assert!(desktop.app_windows[&0] == original);
        assert!(desktop.window_mut(original).unwrap().is_visible());
        desktop.open_document(path.clone()).unwrap();
        desktop.open_document(path.clone()).unwrap();
        let documents = desktop.document_windows.clone();
        assert_eq!(documents.len(), 2);
        desktop.sync_taskbar();
        assert_eq!(desktop.window_tasks.len(), 3);
        let document_task = desktop.window_tasks.iter().find(|task| task.info.target == WindowTarget::Terminal(documents[1])).unwrap();
        let (menu, hide) = (document_task.menu, document_task.hide);
        MenuEvents::on_command(&mut desktop, menu, hide, Commands::HideWindow);
        assert!(!desktop.window_mut(documents[1]).unwrap().is_visible());
        assert!(!desktop.window_mut(documents[1]).unwrap().is_closing());
        let restore = desktop.window_selectors.iter().find(|entry| entry.1 == WindowTarget::Terminal(documents[1])).unwrap().0;
        let background = desktop.background_menu;
        MenuEvents::on_command(&mut desktop, background, restore, Commands::SelectWindow);
        assert!(desktop.window_mut(documents[1]).unwrap().is_visible());
        for handle in &documents { pump_until(desktop.window_mut(*handle).unwrap(), 'A'); }
        assert_eq!(std::fs::read(capture).unwrap(), path.as_os_str().as_bytes());
        let visibility = desktop.hide_for_terminal_lock();
        for handle in &documents { assert!(!desktop.window_mut(*handle).unwrap().is_visible()); }
        desktop.restore_after_terminal_unlock(visibility);
        for handle in &documents { assert!(desktop.window_mut(*handle).unwrap().is_visible()); }
        WindowEvents::on_cancel(desktop.window_mut(documents[0]).unwrap());
        assert!(!desktop.window_mut(original).unwrap().is_closing());
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        app.run();
        runtime.block_on(crate::runtime::processes::finish_shutdown());
    }
    #[test]
    fn resizing_regroups_and_restores_apps_with_panel_enabled_or_disabled() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let _entered = runtime.enter();
        let dir = TestDir::new();
        struct OfflineStatus;
        impl crate::platform::linux::StatusReader for OfflineStatus {
            fn read(&self) -> crate::platform::linux::StatusSnapshot {
                crate::platform::linux::StatusSnapshot {
                    network: crate::platform::linux::NetworkStatus::Offline,
                    battery: None,
                    ..Default::default()
                }
            }
        }
        // Launch three quiet windows and verify grouping, status space, and
        // restoration across wide/narrow/wide terminal sizes.
        // On shrink, windows now fit completely inside the PTY. Growing keeps
        // that valid geometry while restoring the full taskbar entries.
        for (enabled, wide, narrow, restored) in [
            (false, 0x5831026DC2ABAA4Bu64, 0xB56DFF8BEC42D920u64, 0x3A67E0AF22C13549u64),
            (true, 0xF1D933FAA1821C65u64, 0x99BA8092B4ADADF6u64, 0x4D46D84DC7E63417u64),
        ] {
            let mut shortcuts = Vec::new();
            for name in [
                "First Application",
                "Second Application",
                "Third Application",
            ] {
                let mut shortcut: Shortcut =
                    toml::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shortcuts/sh.toml"))).unwrap();
                shortcut.name = name.into();
                shortcut.category = Some("User".into());
                shortcut.command = "/bin/sh".into();
                shortcut.args = vec!["-c".into(), "read answer".into()];
                shortcuts.push(shortcut);
            }
            let mut preferences = Preferences::default();
            preferences.panel.enabled = enabled;
            preferences.panel.show_clock = false;
            preferences.panel.show_date = false;
            preferences.panel.show_battery = false;
            preferences.panel.show_cpu = false;
            preferences.panel.show_ram = false;
            preferences.panel.show_disk = false;
            preferences.panel.show_network_usage = false;
            let mut desktop = MyDesktop::new(
                shortcuts,
                preferences,
                dir.path().join("preferences.toml"),
                None,
                Arc::new(NoSystemActions),
            );
            desktop.status = StatusMonitor::new(Arc::new(OfflineStatus));
            desktop.status.snapshot.network = crate::platform::linux::NetworkStatus::Offline;
            let mut launch = String::from("Paint.Enable(false)\n");
            for index in 0..3 {
                launch.push_str("Mouse.Click(15,0,left)\nKey.Pressed(Home)\nKey.Pressed(Down)\nKey.Pressed(Down)\nKey.Pressed(Right)\nKey.Pressed(Home)\n");
                for _ in 0..index { launch.push_str("Key.Pressed(Down)\n"); }
                launch.push_str("Key.Pressed(Enter)\n");
            }
            let overflow_actions = if std::env::var_os("DESKTOP_TUI_OVERFLOW_ACTIONS").is_some() {
                "Mouse.Click(35,0,left)\nKey.Pressed(Home)\nKey.Pressed(Enter)\nPaint('taskbar-actions')\nKey.Pressed(Escape)\nMouse.Click(15,0,left)\nKey.Pressed(Home)\nKey.Pressed(Down)\nKey.Pressed(Down)\nKey.Pressed(Right)\nKey.Pressed(Home)\nKey.Pressed(Down)\nKey.Pressed(Down)\nKey.Pressed(Enter)\n"
            } else { "" };
            let script = format!("{launch}Paint.Enable(true)\nPaint('initial')\nCheckHash({wide:#X})\nResize(80,24)\nPaint('narrow')\nCheckHash({narrow:#X})\n{overflow_actions}Resize(200,24)\nPaint('wide restored')\nCheckHash({restored:#X})");
            let app = App::debug(200, 24, &script)
                .desktop(desktop)
                .app_bar()
                .build()
                .unwrap();
            app.run();
            runtime.block_on(crate::runtime::processes::finish_shutdown());
        }
    }
    struct ProcessCleanup(Vec<(async_channel::Sender<Input>, u32)>);
    impl Drop for ProcessCleanup {
        fn drop(&mut self) {
            for (tx, _) in &self.0 {
                let _ = tx.try_send(Input::Data(b"\n\n".to_vec()));
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while self
                .0
                .iter()
                .any(|(_, pid)| std::path::Path::new("/proc").join(pid.to_string()).exists())
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    struct NoSystemActions;
    impl SystemActionRunner for NoSystemActions {
        fn run(&self, _action: SystemAction) -> Result<(), String> {
            panic!("system actions must not run in this test")
        }
    }
    fn first_cell(window: &mut TuiWindow) -> Character {
        let canvas = window.canvas;
        *window
            .control_mut(canvas)
            .unwrap()
            .drawing_surface_mut()
            .char(0, 0)
            .unwrap()
    }
    fn pump_until(window: &mut TuiWindow, expected: char) {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while first_cell(window).code != expected {
            TimerEvents::on_update(window, 0);
            assert!(
                std::time::Instant::now() < deadline,
                "terminal did not produce {expected}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    #[test]
    fn terminal_lock_reuses_saved_password_and_never_downgrades_broken_settings() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let path = dir.path().join("preferences.toml");
        let mut preferences = Preferences::default();
        preferences.terminal_lock =
            Some(crate::runtime::LockCredential::new("reusable", "reusable").unwrap());
        preferences.save(&path, None).unwrap();
        for (password, remains_locked) in [("wrong", true), ("reusable", false)] {
            // Simulate a fresh instance whose in-memory palette has no credential.
            let mut desktop = MyDesktop::new(
                vec![],
                Preferences::default(),
                path.clone(),
                None,
                Arc::new(NoSystemActions),
            );
            let app = App::debug(80,24,&format!("Key.TypeText('{password}')\nKey.Pressed(Enter)\nKey.Pressed(Escape)\nPaint('end')")).build().unwrap();
            desktop.lock_terminal();
            assert_eq!(desktop.terminal_locked, remains_locked);
            app.run();
        }
        std::fs::write(&path, "terminal_lock = 'broken'").unwrap();
        let mut desktop =
            MyDesktop::new(vec![], preferences, path, None, Arc::new(NoSystemActions));
        let app = App::debug(80,24,"Key.Pressed(Enter)\nKey.TypeText('temporary')\nKey.Pressed(Tab)\nKey.TypeText('temporary')\nKey.Pressed(Enter)\nPaint('end')").build().unwrap();
        desktop.lock_terminal();
        assert!(
            !desktop.terminal_locked,
            "invalid storage must show an error, never permit temporary-password setup"
        );
        app.run();
    }
    #[test]
    fn applying_preferences_recolors_visible_and_hidden_windows_without_restarting_apps() {
        let _ui_lock = UI_LOCK.lock().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _entered = runtime.enter();
        let dir = TestDir::new();
        let mut shortcut: Shortcut = toml::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shortcuts/sh.toml"))).unwrap();
        shortcut.command = "/bin/sh".into();
        shortcut.args = vec![
            "-c".into(),
            r"printf '\033[31mA'; read answer; printf '\033[H\033[0mZ'; read answer".into(),
        ];
        shortcut.window.size = Some(crate::config::WindowSize {
            width: 30,
            height: 8,
        });
        shortcut.terminal.background_color = None;
        let mut overridden = shortcut.clone();
        overridden.terminal.background_color =
            Some(crate::config::BackgroundColor { r: 7, g: 8, b: 9 });
        let old = Preferences::default();
        let mut desktop = MyDesktop::new(
            vec![shortcut.clone(), overridden],
            old.clone(),
            dir.path().join("preferences.toml"),
            None,
            Arc::new(NoSystemActions),
        );
        let app = App::debug(80, 24, "Paint('live windows')").build().unwrap();
        for index in 0..2 {
            desktop
                .create_window(index, shortcut.command.clone(), shortcut.args.clone())
                .unwrap();
        }
        let handles = [desktop.app_windows[&0], desktop.app_windows[&1]];
        let mut pids = vec![];
        let mut cleanup = ProcessCleanup(vec![]);
        for handle in handles {
            let window = desktop.window_mut(handle).unwrap();
            let ckc = window.custom_keyboard_control;
            let rx = window.control(ckc).unwrap().rx.clone();
            match rx.recv_blocking().unwrap() {
                Output::Pid(pid) => {
                    pids.push(pid);
                    cleanup
                        .0
                        .push((window.control(ckc).unwrap().tx.clone(), pid));
                }
                other => panic!("{other:?}"),
            }
            pump_until(window, 'A');
        }
        desktop.window_mut(handles[1]).unwrap().set_visible(false);
        let mut next = old;
        next.terminal.ansi[1] = Rgb(11, 12, 13);
        next.terminal.background = Rgb(21, 22, 23);
        next.terminal.foreground = Rgb(31, 32, 33);
        desktop.apply_preferences(next.clone());
        for (index, handle) in handles.into_iter().enumerate() {
            let window = desktop.window_mut(handle).unwrap();
            assert_eq!(first_cell(window).code, 'A');
            assert_eq!(first_cell(window).foreground, next.terminal.ansi[1].color());
            assert_eq!(
                first_cell(window).background,
                if index == 0 {
                    next.terminal.background.color()
                } else {
                    Color::RGB(7, 8, 9)
                }
            );
            assert_eq!(window.is_visible(), index == 0);
            let control = window.control(window.custom_keyboard_control).unwrap();
            control
                .tx
                .send_blocking(Input::Data(b"\n".to_vec()))
                .unwrap();
            pump_until(window, 'Z');
            assert_eq!(
                first_cell(window).foreground,
                next.terminal.foreground.color()
            );
        }
        let visibility = desktop.hide_for_terminal_lock();
        assert!(desktop.terminal_locked);
        assert!(DesktopEvents::on_close(&mut desktop) == ActionRequest::Deny);
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        MenuEvents::on_command(
            &mut desktop,
            Handle::None,
            Handle::None,
            Commands::Preference,
        );
        MenuEvents::on_select(&mut desktop, Handle::None, Handle::None, Commands::Grid);
        assert!(desktop.arrange_method.is_none());
        for handle in handles {
            let window = desktop.window_mut(handle).unwrap();
            assert!(!window.is_visible());
            assert!(
                !window
                    .control(window.custom_keyboard_control)
                    .unwrap()
                    .tx
                    .is_closed()
            );
            assert_eq!(first_cell(window).code, 'Z');
        }
        for pid in &pids {
            assert!(std::path::Path::new("/proc").join(pid.to_string()).exists());
        }
        desktop.restore_after_terminal_unlock(visibility);
        assert!(!desktop.terminal_locked);
        assert!(desktop.window_mut(handles[0]).unwrap().is_visible());
        assert!(!desktop.window_mut(handles[1]).unwrap().is_visible());
        // Existing arrangement and explicit Exit still work with the updated windows.
        desktop.arrange_windows(desktop::ArrangeWindowsMethod::Grid);
        MenuEvents::on_command(&mut desktop, Handle::None, Handle::None, Commands::Exit);
        app.run();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        for pid in pids {
            while std::path::Path::new("/proc").join(pid.to_string()).exists() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "Exit left application {pid} running"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    #[test]
    fn empty_desktop_stays_open_for_escape_and_alt_keys() {
        // Capture the debug backend's paint probes in a subprocess: an early
        // application exit would otherwise skip the rest of the script silently.
        const CHILD_ENV: &str = "DESKTOP_TUI_INPUT_TEST_CHILD";
        if std::env::var_os(CHILD_ENV).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ui::desktop::view::tests::empty_desktop_stays_open_for_escape_and_alt_keys", "--nocapture"])
                .env(CHILD_ENV, "1")
                .output()
                .unwrap();

            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert_eq!(stdout.matches("desktop-input-alive").count(), 2, "Desktop exited before the input probe");
            assert!(!stdout.contains("desktop-exit-failed"), "Desktop > Exit did not close the application");
            return;
        }

        let _ui_lock = UI_LOCK.lock().unwrap();
        let dir = TestDir::new();
        let mut script = String::from("Paint.Enable(false)\nKey.Modifier(Alt)\n");
        for key in ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M',
                    'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z',
                    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9'] {
            script.push_str(&format!("Key.Pressed(Alt+{})\n", key));
        }
        script.push_str("Key.Pressed(Alt+Left)\nKey.Pressed(Alt+F4)\n");
        script.push_str("Key.Modifier(None)\nKey.Pressed(Escape)\nKey.Pressed(A)\n");
        script.push_str("Mouse.Click(4,0,left)\nKey.Pressed(Escape)\n");
        script.push_str("Paint.Enable(true)\nPaint('desktop-input-alive')\n");
        script.push_str("Mouse.Click(4,0,left)\nKey.Pressed(Down)\nKey.Pressed(End)\nKey.Pressed(Enter)\nPaint('desktop-exit-failed')\n");

        for shortcuts in [vec![], vec![toml::from_str::<Shortcut>(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/shortcuts/helix.toml"))).unwrap()]] {
            let app = App::debug(80, 25, &script)
                .desktop(MyDesktop::new(
                    shortcuts,
                    Preferences::default(),
                    dir.path().join("preferences.toml"),
                    None,
                    Arc::new(NoSystemActions),
                ))
                .app_bar()
                .color_schema(false)
                .build()
                .unwrap();

            app.run();
        }
    }
}

#[cfg(test)]
mod kanban_tests {
    use super::*;
    use crate::test_support::{TestDir,UI_LOCK};
    struct NoPower;
    impl SystemActionRunner for NoPower { fn run(&self,_: SystemAction) -> Result<(),String> { panic!("Canceled guard must not request power") } }
    fn desktop(dir: &TestDir) -> MyDesktop { MyDesktop::new(vec![],Preferences::default(),dir.path().join("settings.toml"),None,Arc::new(NoPower)) }
    #[test]
    fn kanban_launcher_multiple_windows_taskbar_workspace_lock_and_cleanup() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new();
        let mut desktop = desktop(&dir); let _app = App::debug(100,30,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.launch_application(AppId::Kanban); desktop.launch_application(AppId::Kanban);
        assert_eq!(desktop.kanban_windows.len(),2); let a = desktop.kanban_windows[0]; let b = desktop.kanban_windows[1];
        desktop.hide_window(WindowTarget::Kanban(a)); desktop.sync_taskbar();
        assert!(desktop.window_tasks.iter().any(|task| task.info.target == WindowTarget::Kanban(b)));
        desktop.move_to_workspace(WindowTarget::Kanban(b),1); desktop.focus_window(WindowTarget::Kanban(b)); assert_eq!(desktop.active_workspace,1);
        let lock = desktop.hide_for_terminal_lock(); assert!(!desktop.windowt(b).unwrap().is_visible()); desktop.restore_after_terminal_unlock(lock);
        assert!(desktop.windowt(b).unwrap().is_visible()); assert!(!desktop.windowt(a).unwrap().is_visible());
        assert!(desktop.session_snapshot().windows.is_empty(),"Untitled boards must stay outside session storage");
        desktop.close_window(WindowTarget::Kanban(b)); TimerEvents::on_update(desktop.window_mut(b).unwrap(),0); assert!(desktop.window_info(WindowTarget::Kanban(b)).is_none());
    }
    #[test]
    fn kanban_duplicate_paths_focus_existing_window_and_sessions_keep_saved_paths() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new(); let path = dir.path().join("board.kanban");
        crate::ui::native::kanban::tests::save_fixture(&path);
        let mut desktop = desktop(&dir); let _app = App::debug(100,30,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.open_file(path.clone()); let handle = desktop.kanban_windows[0];
        let deadline = Instant::now()+Duration::from_secs(5);
        while desktop.windowt(handle).unwrap().document_path().is_none() { assert!(Instant::now()<deadline); TimerEvents::on_update(desktop.window_mut(handle).unwrap(),0); std::thread::yield_now(); }
        let alias = dir.path().join("alias.kanban"); std::os::unix::fs::symlink(&path,&alias).unwrap();
        desktop.hide_window(WindowTarget::Kanban(handle)); desktop.open_file(alias); assert_eq!(desktop.kanban_windows.len(),1); assert!(desktop.windowt(handle).unwrap().is_visible());
        let snapshot = desktop.session_snapshot(); assert_eq!(snapshot.windows.len(),1);
        assert!(matches!(&snapshot.windows[0].launch,SavedLaunch::Native { app,path: Some(_) } if app == "kanban"));
        let restored = desktop.restore_window(snapshot.windows[0].clone()).unwrap(); assert_eq!(restored,WindowTarget::Kanban(handle));
    }
    #[test]
    fn kanban_close_reveals_hidden_board_on_another_workspace_before_guarding() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new(); let mut desktop = desktop(&dir);
        let _app = App::debug(100,30,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.open_kanban(None); let handle = desktop.kanban_windows[0]; let target = WindowTarget::Kanban(handle);
        desktop.move_to_workspace(target,1); assert!(!desktop.windowt(handle).unwrap().is_visible());
        desktop.close_window(target); assert_eq!(desktop.active_workspace,1); assert!(desktop.windowt(handle).unwrap().is_visible());
        TimerEvents::on_update(desktop.window_mut(handle).unwrap(),0); assert!(desktop.windowt(handle).unwrap().is_closing());
    }
    #[test]
    fn kanban_guard_defers_session_restoration_until_decisions_finish() {
        let _lock = UI_LOCK.lock().unwrap(); let dir = TestDir::new(); let mut desktop = desktop(&dir);
        let _app = App::debug(100,30,"").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
        desktop.open_kanban(None); desktop.guard_desktop(DesktopIntent::Power(SystemAction::Shutdown));
        desktop.restore_queue.push_back(crate::config::session::SavedWindow { launch: SavedLaunch::Native { app: "Snake".into(),path: None },workspace: 0,hidden: false,x: 0,y: 0,width: 30,height: 15 });
        desktop.poll_session_io(); assert!(desktop.game_windows.is_empty()); assert_eq!(desktop.restore_queue.len(),1);
    }
    #[test]
    fn kanban_mixed_guard_cancellation_keeps_approved_documents_frozen_and_all_apps_open() {
        let _lock = UI_LOCK.lock().unwrap();
        for intent in [DesktopIntent::Exit,DesktopIntent::Power(SystemAction::Shutdown),DesktopIntent::Power(SystemAction::Restart)] {
            let dir = TestDir::new();
            let mut desktop = desktop(&dir); let _app = App::debug(100,30,"Key.Pressed(Alt+D)\nKey.Pressed(Escape)").app_bar().timers_count(32).build().unwrap(); DesktopEvents::on_start(&mut desktop);
            desktop.open_paint(None); desktop.open_kanban(None); desktop.open_kanban(None); desktop.open_game(GameKind::Puzzle2048);
            let paint = desktop.paint_window; let a = desktop.kanban_windows[0]; let b = desktop.kanban_windows[1]; let game = desktop.game_windows[&GameKind::Puzzle2048];
            crate::ui::native::kanban::tests::dirty(desktop.window_mut(a).unwrap()); crate::ui::native::kanban::tests::dirty(desktop.window_mut(b).unwrap());
            desktop.hide_window(WindowTarget::Kanban(b)); desktop.guard_desktop(intent);
            TimerEvents::on_update(desktop.window_mut(paint).unwrap(),0); desktop.poll_desktop_guard();
            TimerEvents::on_update(desktop.window_mut(a).unwrap(),0); desktop.poll_desktop_guard();
            assert!(crate::ui::native::kanban::tests::frozen(desktop.windowt(a).unwrap()));
            assert!(desktop.windowt(b).unwrap().is_visible(),"Current guard must reveal a hidden board");
            TimerEvents::on_update(desktop.window_mut(b).unwrap(),0); desktop.poll_desktop_guard();
            assert!(desktop.pending_desktop.is_none()); assert!(!desktop.system_actions.is_pending()); assert!(!desktop.windowt(game).unwrap().is_closing());
            assert!(!desktop.windowt(paint).unwrap().is_closing());
            for handle in [a,b] { let window = desktop.windowt(handle).unwrap(); assert!(!window.is_closing()); assert!(crate::ui::native::kanban::tests::is_dirty(window)); assert!(!crate::ui::native::kanban::tests::frozen(window)); }
        }
    }
}
