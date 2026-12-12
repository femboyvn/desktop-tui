# Codebase guide

Desktop-TUI is an experimental terminal desktop that launches command-line apps
inside movable AppCUI windows. This repository is one Rust 2024 package with a
single binary entry point, `src/main.rs`. It has no library target, workspace
members beyond itself, or CI workflow. Desktop input regression tests live in
`src/ui/desktop/view.rs`.

This is the owner's personal version, developed independently of the original
parent project. Repository visibility may be public. Keep work local or in the
owner-approved `femboyvn/desktop-tui` repository; do not send contributions,
issues, or pull requests to the parent or other forks, or sync development with
them. Follow [AGENTS.md](AGENTS.md) to verify a destination's identity and fork
status before any authorized push. `publish = false` in
[Cargo.toml](Cargo.toml) disables Cargo package publishing; it does not control Git
hosting visibility. Preserve the inherited MIT license and attribution.

Read [AGENTS.md](AGENTS.md) for the working and Git workflow,
[CODING_CONVENTION.md](CODING_CONVENTION.md) for editing conventions, and
[HOW_TO_IMPLEMENT_A_FUNCTION.md](HOW_TO_IMPLEMENT_A_FUNCTION.md) for implementation
and verification steps.
The focused command guides are [HOW_TO_RUN.md](HOW_TO_RUN.md) and
[HOW_TO_TEST.md](HOW_TO_TEST.md); personal development and handoff expectations are in
[CONTRIBUTE.md](CONTRIBUTE.md).

## Setup and commands

Use a Rust toolchain that supports edition 2024, Cargo, and a native compiler/linker.
The native Music Player uses a C compiler to build its miniaudio device bridge;
Symphonia handles decoding and seeking in Rust. Its codecs and backend are compiled into the desktop;
runtime playback uses the host's working audio drivers and session.
Install the rustfmt and Clippy components if needed:

```sh
rustup component add rustfmt clippy
cargo build --locked
cargo run --locked -- --help
```

There is no `rust-toolchain.toml` or declared `rust-version`; an exact minimum
supported Rust version has not been established. `Cargo.lock` is tracked and
should be used for reproducible dependency selection. A first build needs access
to the package registry unless dependencies are cached.
The Carboxyl integration and pinned terminal core were checked with Rust 1.97.1.

The selected UI backend is CrossTerm, with true-color support enabled on AppCUI.
Linux PTYs, primarily over SSH, are the runtime target; a graphical session and
X11 forwarding are not required. The input thread checks kernel PTY dimensions
every 100 ms while idle as well as accepting resize notifications. Current
tiling follows resizing and is reapplied when a workspace or locked desktop is
revealed. Ordinary windows are clamped into the available desktop on shrink.
The `virtual-terminal` dependency uses a Unix PTY; use a Unix-like environment for
development and manual verification. Linux is the supported application target; platform-specific configuration
paths do not establish support for other operating systems. Native build
requirements can also come from dependency default features; use build diagnostics
to identify missing system libraries rather than disabling backends incidentally.

An optional `nix-shell` uses [shell.nix](shell.nix) for assorted native tools,
libraries, and sample TUI programs. It imports unpinned `<nixpkgs>` and does not
install the Rust toolchain itself. It is not required for the standard Cargo workflow.

| Command | Purpose |
| --- | --- |
| `cargo check --locked` | Type-check the binary without producing the executable. |
| `cargo build --locked` | Build the debug executable in `target/debug/`. |
| `cargo build --locked --release` | Build with the size-focused release profile. |
| `cargo test --locked` | Compile and run the unit tests. |
| `cargo clippy --locked --all-targets` | Check Rust code, including test targets, for lint diagnostics. |
| `cargo fmt --all -- --check` | Invoke rustfmt; formatting is deliberately disabled by configuration. |
| `cargo run --locked -- ./shortcuts` | Start the interactive desktop with the repository examples. |
| `git diff --check` | Check tracked patch whitespace; inspect new files separately. |

Add `--offline` to Cargo build/check/test/lint commands only if all needed
dependencies are cached. The sample shortcuts refer to external executables;
install the relevant program or use a small custom shortcut directory for manual
checks. The full desktop requires a real terminal. `--help` exits through Clap
before terminal initialization and is suitable for a noninteractive CLI check.
`--doctor` also exits before terminal setup and directory creation, reporting
configuration/tool availability with a meaningful exit status.

## Repository map

| Path | Responsibility / main symbols |
| --- | --- |
| [src/main.rs](src/main.rs) | Module declarations, Tokio runtime, configuration directory selection, shortcut parsing, AppCUI setup and event loop. |
| [src/args.rs](src/args.rs) | Clap-derived `Args`; optional positional `shortcut_dir: Option<PathBuf>` and read-only `--doctor`. |
| [src/config/catalog.rs](src/config/catalog.rs) | Starter merge, application IDs, categories, and native/external catalog entries. |
| [src/runtime/latest.rs](src/runtime/latest.rs), [src/runtime/images.rs](src/runtime/images.rs), [src/runtime/files.rs](src/runtime/files.rs) | Bounded latest-request workers, image decode/geometry/render preparation, and directory enumeration. |
| [src/runtime/files/disk_usage.rs](src/runtime/files/disk_usage.rs) | Cancellable disk scans, progress, raw path components, subtree totals and two size orderings. |
| [src/runtime/processes.rs](src/runtime/processes.rs) | Managed PTY runner, independent PID observation, asynchronous process-tree cleanup, and shutdown task draining. |
| [src/runtime/music.rs](src/runtime/music.rs) | Bounded audio input, retained encoded streams, coalesced playback worker/state snapshots, and device cleanup after the event loop. |
| [src/runtime/music/spectrum.rs](src/runtime/music/spectrum.rs) | Preallocated bounded capture, per-channel Hann/FFT analysis, 16 logarithmic bands, and bar/peak decay. |
| [src/runtime/kanban.rs](src/runtime/kanban.rs), [src/ui/native/kanban.rs](src/ui/native/kanban.rs) | Stable ordered board/task model, bounded versioned files and worker leases; multiwindow board control, dialogs and deferred guards. |
| [src/runtime/ascii_paint.rs](src/runtime/ascii_paint.rs) | Bounded RGB cell document, grouped undo/redo, project/text validation, atomic writes, and one-operation file worker. |
| [src/ui/native/ascii_paint.rs](src/ui/native/ascii_paint.rs) | Paint canvas input/rendering, brush/dimensions dialogs, file actions, and unsaved-action guard. |
| [src/runtime/pdf.rs](src/runtime/pdf.rs) | Bounded anonymous PDF snapshots, Poppler metadata/page rendering, cancellation, timeouts, and helper reaping after the event loop. |
| [src/ui/native/](src/ui/native/) | Native Image Viewer, PDF Reader, File Browser, Music Player, ASCII Paint, Kanban, and game windows and controls. |
| [src/ui/native/disk_usage.rs](src/ui/native/disk_usage.rs), [disk_usage/](src/ui/native/disk_usage/) | Disk Usage window, synchronized treemap and list, Graphite colors, shared layout and hit testing. |
| [src/ui/native/clock.rs](src/ui/native/clock.rs), [clock/digital.rs](src/ui/native/clock/digital.rs), [clock/pride.rs](src/ui/native/clock/pride.rs) | Resizable analog and digital faces including Flip, Binary, Word and rainbow Pride clocks. The desktop timer and visibility transitions sample local time. |
| [src/ui/native/calendar.rs](src/ui/native/calendar.rs), [calendar/quarter.rs](src/ui/native/calendar/quarter.rs), [calendar/systems.rs](src/ui/native/calendar/systems.rs) | Monday-first views from Day to Decade with an independent secondary calendar. Clipped labels drive painting and mouse input for both parts of each date. |
| [src/runtime/calendar.rs](src/runtime/calendar.rs) | Offline date conversions. `calendrical_calculations` provides fixed-zone lunisolar years, Hebrew year information and civil Hijri arithmetic. Moon phases share Vietnamese month starts and use `astro` for quarter and full moon times. Each window caches up to twelve lunisolar years. |
| [src/config/time_tools.rs](src/config/time_tools.rs), [src/config/state_file.rs](src/config/state_file.rs) | Desktop-owned face, view and date system choices, coalesced background saves, and bounded reads and atomic writes shared with workspace snapshots. |
| [src/ui/native/games.rs](src/ui/native/games.rs), [src/ui/native/games/](src/ui/native/games/) | Shared game window/input/rendering and bounded Snake, 2048, and Minesweeper rules. |
| [src/config/shortcuts.rs](src/config/shortcuts.rs) | Serde types generated through `nestify::nest!`; `parse_shortcut_dir` loads exact .toml files deterministically, validates unique names/identities, retains source paths and resolves launcher directories. |
| [src/ui/desktop/view.rs](src/ui/desktop/view.rs) | `MyDesktop`, app-bar menus, shortcut-to-window handles, launch/show/hide/close commands, arrangement, preferences/locking integration, and panel updates. |
| [src/ui/desktop/palette.rs](src/ui/desktop/palette.rs), [src/ui/desktop/workflow.rs](src/ui/desktop/workflow.rs) | Searchable command palette, shortcut rebinding, file associations, live catalog reload and desktop actions. |
| [src/ui/desktop/launchers.rs](src/ui/desktop/launchers.rs) | Worker-backed TOML launcher manager and read-only diagnostics modal. |
| [src/runtime/activity.rs](src/runtime/activity.rs), [src/ui/desktop/activity.rs](src/ui/desktop/activity.rs) | Bounded session activity, unread indicator, and live Activity dialog. |
| [src/ui/desktop/workspaces.rs](src/ui/desktop/workspaces.rs), [src/config/session.rs](src/config/session.rs) | Four-workspace membership/visibility, bounded session storage, opt-in restoration and exit snapshots. |
| [src/config/workflow.rs](src/config/workflow.rs) | Defaulted palette binding and extension-to-stable-application associations stored with preferences. |
| [src/runtime/clipboard.rs](src/runtime/clipboard.rs) | Bounded asynchronous system/internal clipboard service, helper ownership, cancellation and shutdown. |
| [src/runtime/files/operations.rs](src/runtime/files/operations.rs), [src/runtime/files/state.rs](src/runtime/files/state.rs) | Background filesystem mutations, safe publication/trash and bounded persistent browser state. |
| [src/platform/diagnostics.rs](src/platform/diagnostics.rs) | Read-only configuration, executable, bundled browser, PDF and clipboard availability report. |
| [src/ui/terminal/window.rs](src/ui/terminal/window.rs) | `TuiWindow`, child command/channels, canvas updates, resize synchronization, shutdown, file/folder selection. |
| [src/ui/terminal/keyboard.rs](src/ui/terminal/keyboard.rs) | `CustomKeyboardControl`; UTF-8/application-cursor keys, paste, mouse translation, input queue errors, and focused child cursor painting. |
| [src/runtime/terminal.rs](src/runtime/terminal.rs) | `TerminalParser` facade over pinned vendored WezTerm core; incremental byte feeds, grapheme projection, bounded history/viewports, selection/literal search, modes/cursor, mouse/paste encoding, bounded query replies, and palette resolution. |
| [src/ui/terminal/input_queue.rs](src/ui/terminal/input_queue.rs) | Ordered nonblocking 256 KiB pending input; adjacent motion/resize coalescing, small PTY writes, and explicit exhaustion errors. |
| [src/config/preferences.rs](src/config/preferences.rs), [src/config/preferences/](src/config/preferences/) | Settings models/defaults, atomic storage, palette presets, palette drafts, and password-editing drafts. |
| [src/config/preferences/ascii_background.rs](src/config/preferences/ascii_background.rs), [src/runtime/ascii_background.rs](src/runtime/ascii_background.rs) | Validated ASCII background text and bounded regular-file loading for Preference > Background. |
| [src/ui/desktop/](src/ui/desktop/) | Desktop status panel, offline Help, and system-action confirmation alongside the main view. |
| [src/ui/preferences/](src/ui/preferences/) | Preferences dialog and its custom controls. |
| [src/ui/locking/](src/ui/locking/) | Secret input, temporary-password setup, and the lock screen with private retry/input boundaries. |
| [src/ui/theme.rs](src/ui/theme.rs) | AppCUI theme construction. |
| [src/runtime/locking.rs](src/runtime/locking.rs) | Password credential creation, verification, and bounded serialization. |
| [src/platform/linux/](src/platform/linux/) | Linux status readings, resource sampling, and system actions. |
| [src/platform/bundled.rs](src/platform/bundled.rs) | Resolve a bare `carboxyl` command to an executable sibling `libexec/carboxyl`, preserving explicit command paths and opaque OS path bytes. |
| [scripts/package-linux.py](scripts/package-linux.py), [packaging/](packaging/) | Build the Linux x86-64 archive with pinned checksum-verified Carboxyl, notices, provenance and sample shortcuts. |
| [src/test_support.rs](src/test_support.rs) | Test-only temporary directories and the shared UI lock. |
| [src/utils.rs](src/utils.rs) | Unregistered helper file, outside the module tree. |
| [shortcuts/](shortcuts/) | Example TOML launchers; the Linux package includes Carboxyl, while other external commands require installation. |
| [backgrounds/](backgrounds/) | Plain ASCII artwork examples for desktop backgrounds. |
| [Cargo.toml](Cargo.toml), [Cargo.lock](Cargo.lock) | Package/dependency declarations and tracked dependency resolution. |
| [vendor/](vendor/README.md) | Local AppCUI 0.4.6 Unicode/input/rendering changes and pinned `tattoy-wezterm-term` 0.1.0-fork.5 core with licenses/provenance. |
| [.cargo/config.toml](.cargo/config.toml) | Development/release profiles; release uses `opt-level = "z"`, LTO, one codegen unit, and symbol stripping. |
| [rustfmt.toml](rustfmt.toml) | `disable_all_formatting = true`; preserve manual source style. |
| [.agents/skills/](.agents/skills/) | Repository-local brainstorming, testing, and OS integration workflows; see `AGENTS.md` for selection and invocation. |
| [.gitignore](.gitignore) | Ignores Cargo output, IDE directories, and `.DS_STORE`. |
| [README.md](README.md), [LICENSE](LICENSE) | User instructions, shortcut example, and MIT license. |

Layers use named module files alongside child folders, such as
`ui/desktop.rs` and `ui/desktop/`. Group entry files declare private implementation
modules and expose shared types and entry points through crate-scoped re-exports.

## Runtime flow

1. `main` resolves configuration paths and handles `--doctor` before terminal
   initialization or directory creation. Normal startup loads `preferences.toml`
   through `config::preferences`. With no shortcut argument, shortcuts use the
   settings directory derived from
   `ProjectDirs::from("com", "Julien-cpsn", "desktop-tui")`. An explicit shortcut
   directory does not change the settings location. The shortcut directory is
   created if necessary.
2. `parse_shortcut_dir` recursively walks the selected directory, deserializes
   exact `.toml` files in sorted path order, excludes the system settings file and AI Chat’s own settings file,
   reports traversal/read/TOML errors, rejects duplicate names/IDs and sorts by
   taskbar position. Source-relative launcher working directories become absolute.
3. `MyDesktop::new` merges external starters without replacing user shortcuts.
   `on_start` creates Desktop/Application/Tilling menus and registers external
   shortcut command menus. Visible open windows receive taskbar buttons in opening
   order; hidden windows are listed under Application > Background windows.
   A 100 ms desktop timer handles clock/panel updates, pending system actions
   and session I/O. Linux readings refresh in the background. Apps start on
   menu/palette commands; native IDs and retained external runtime
   slots dispatch independently of categories or labels. Live reload matches
   stable launcher IDs, updates enabled slots and retains removed entries while
   their windows remain alive. The application requests 255 AppCUI timer
   slots for native windows and independently opened documents.
4. `MyDesktop::create_window` passes the selected command, args, and window/terminal
   options to `TuiWindow::new`. Placeholder dialogs resolve `<FILE_PATH>` and
   `<FOLDER_PATH>` in both the executable and individual arguments before launch,
   preserving OS path bytes. A bare `carboxyl` then prefers the executable-relative
   `libexec/carboxyl` companion; explicit executable paths are preserved and a
   missing companion keeps PATH lookup. Selected editor document paths are appended as opaque
   arguments after that resolution.
5. `TuiWindow::new` configures a `virtual_terminal::Command`, creates a canvas and
   keyboard control, starts a 25 ms UI timer, and starts a managed runner on Tokio. Its supervisor observes PID messages
   independently of UI polling and forwards output through a bounded channel.
   Program and arguments are passed separately; the repository does not implicitly
   invoke a shell. A shell is used only when the shortcut explicitly names one.
6. The terminal control and window share `Rc<RefCell<TerminalParser>>` on the UI thread. Focused UTF-8 keys, mode-aware paste, mouse events and query replies enter the ordered nonblocking input queue. Ctrl+C
   is byte 0x03 sent through the normal queue, leaving interrupt handling to the
   child. Desktop preview-key hooks intercept the configured command prefix
   before focused controls only outside menus/modals/locking; pressing it again
   in the palette forwards its encoded key to the originating terminal.
7. Each 25 ms window tick drains at most 64 output messages or 256 KiB, preserving
   a partial oversized message, then projects once to the canvas. PTY stdout and
   stderr are merged. Resize synchronizes PTY, emulator, canvas, input bounds and
   cursor even while output is quiet. Adjacent queued motion and resize updates
   coalesce; text and button transitions retain order. Pending input is capped at
   256 KiB; small writes avoid filling the PTY dependency's message buffer with
   large pastes. Exhaustion reports an error and closes the child through normal
   cleanup. Query replies have a separate 64 KiB buffer with the same error path.
   The child sees `TERM=xterm-256color` and `COLORTERM=truecolor`; image protocols
   are disabled and omitted from capability replies.
   Input closure waits for the runner's final error/exit and remaining output;
   a broken writer with a live child gets a nonblocking one-second grace before
   error cleanup. Only the timer's observed result marks a terminal window closed.
8. Titlebar closure, menu Close, and Desktop Exit share idempotent
   cleanup. A supervisor uses bmart (also used by virtual-terminal) to stop the
   child process tree asynchronously and retains the runner until child wait
   completes. Desktop Exit includes native windows and document handles; `main`
   drains managed runner tasks, clipboard helpers, file mutations, clock/calendar choices, browser state and audio
   workers after the UI loop releases its controls. Music workers coalesce desired controls, stream from bounded
   encoded input. A bounded PCM buffer feeds a nonblocking audio callback;
   closure silences it immediately, and device teardown joins its callback thread.
   The desktop denies AppCUI's Escape close request so an Escape prefix from an
   Alt sequence cannot exit the application.

## Configuration contract

The complete user example lives in [README.md](README.md). Source definitions in
`src/config/shortcuts.rs` govern deserialization:

- `name` and `command` are required; top-level `args` defaults to an empty vector.
- Optional top-level `category` defaults to User when absent or blank. System,
  Utility, User, and Games precede alphabetically ordered additional categories.
  Native File Browser/Disk Usage/Image Viewer/PDF Reader/Music Player/ASCII Paint/Kanban and game entries remain separate from custom
  shortcuts; names matching Terminal, System Performance, Text editor, or Web Browser override
  external starters.
- The `taskbar`, `window`, and `terminal` tables are required. Taskbar position is
  optional; `additional_commands` defaults to empty. Each additional command has
  a required name, executable, and argument list.
- Window booleans (`resizable`, `close_button`, `fixed_position`) are required.
  Window size is optional; `TuiWindow::new` uses 100 by 25 when it is absent.
- Terminal padding and RGB background are optional. The saved terminal palette
  supplies default colors; an explicit shortcut background overrides its background.
  Padding affects both canvas placement and inner dimensions.
- Optional `id` falls back to the name; names and IDs must be unique, including
  starter fallbacks. Optional `working_directory` resolves against its source
  TOML's parent. `source_path` is runtime metadata skipped by Serde; the editor
  retains the original path and raw source so relative cwd/comments are editable.
- Traversal is sorted by filename and strict `.toml` extension; I/O/traversal and
  parse errors include path context. Stable sorting uses `position.unwrap_or(99)`;
  an omitted position is not guaranteed to sort last.
- Defaulted preferences `[workflow]` holds `palette_shortcut = "Ctrl+Space"` and
  extension associations. Rebinding accepts Ctrl/Alt-modified keys or function
  keys, excluding Ctrl+C, Escape and Enter. Open with persists explicit choices
  by native identity or external stable launcher ID, independently of menu slots.
- Workspace, clock/calendar, and browser state use
  `ProjectDirs::state_dir().unwrap_or(data_local_dir())`: `session.toml` for
  windows, `time-tools.toml` for clock face, calendar view and date system, and `state/browser.toml` for browser settings. On Linux this is normally
  `$XDG_STATE_HOME/desktop-tui` or `~/.local/state/desktop-tui`.

## Current boundaries to understand before changing code

These describe the current implementation, not promises to preserve defects:

- Launcher loading rejects ambiguous names/identities and blank names/executables.
  It does not execute tools to validate them; diagnostics resolves executable
  availability, and launch failures use the normal managed error path.
- AppCUI attribute macros generate base fields, command enums, and event wiring.
  Imports and trait implementations that look unused can participate in generated
  code; inspect macro usage before removing them.
- Retained runtime slots connect external menu vectors and `app_windows`;
  categorized launch commands map menu handles to application IDs. Taskbar entries
  have typed window targets and separate popup/selector handles, and are removed
  along with their owned menus on closure. Native windows
  use typed handles; editor documents and extra commands have separate terminal
  handles. Closed windows can
  leave stale handles; callers check whether a handle still resolves. Keep these
  relationships intact when changing launch or close behavior.
- Terminal geometry clamps signed padding to the available client area and inner
  dimensions to 1..=10,000 before canvas/PTY casts. The window timer applies the
  same size and origin to the emulator, canvas and input control, and queues the
  ordered PTY resize while output is quiet or backpressured.
- The pinned terminal core supports incremental UTF-8/escape parsing, alternate
  screens, scrolling, wrapping, cursor state, erase operations, and modes. The
  local grapheme correction joins clusters split across feeds without delaying
  display. AppCUI keeps `Character: Copy` and sparse Surface metadata for full
  graphemes and continuation cells. Composition clips whole glyphs; CrossTerm
  prints each grapheme once and includes metadata in its repaint cache.
  Metadata-free surfaces retain SRF version 1; Unicode metadata uses version 2.
  Outer terminal fonts/shaping determine appearance. No image protocol passthrough
  or browser navigation layer is provided. Surface/emulator/PTY dimensions share
  the existing 10,000-cell-per-axis limit.
- Several error paths currently use `unwrap`, `expect`, or `.ok()`. Their presence
  is not a rule to copy into new fallible code. See the coding conventions.

## Desktop workflow and bounded terminal history

The default Ctrl+Space command palette searches command labels by words and can
launch apps, focus/hide/close tracked windows, open an independent Terminal, and
operate on the originating terminal's Copy/Search/Paste/Live state. Desktop menu
fallback and shortcut rebinding use the same actions. The palette is a modal;
its second prefix returns a forwarding result rather than recursively opening it.
Terminal taskbar and palette identities use the original application name, so
temporary Copy/Search/clipboard feedback in a window title cannot change matches.
Four workspace memberships track deliberate hidden state separately from being
on another workspace. Switching/moving updates visibility without terminating
processes; tiling uses only currently visible windows.

Normal Desktop Exit snapshots windows before cleanup. Session storage accepts
up to 256 windows and reports a limit error without replacing the previous
snapshot if that bound is exceeded. Session I/O
runs in a latest-request worker; storage validates version, workspace/geometry,
path lengths and a 1 MiB file limit. Atomic mode-0600 replacement keeps sessions
separate from launchers. A valid nonempty session is offered for restoration;
no saved application starts until Restore is chosen. Missing applications,
additional commands and files are reported individually. Snapshot entries store
launch identity, actual picker bindings, document path, effective launch
directory, workspace/hidden state and geometry; terminal
output, process memory, unsaved buffers and game state are outside the format.
Invalid/unreadable sessions are reported without silently overwriting them.
While Exit waits for session I/O, windows are hidden and suspended and desktop
launch commands are ignored, preserving the unsaved-work guard's decision.

Primary history retains up to 2,000 rows and `200_000 / width` rows, with an
8 MiB retained grapheme-text budget; live/alternate-screen storage has separate
emulator geometry limits. Budget enforcement prunes the oldest complete rows
while preserving recent history, live rows/cursor and surviving stable row IDs.
It also runs after resize, including while the alternate screen is active. Stable
core row IDs anchor the viewport during new output; eviction clamps it and invalidates evicted selections. Copy mode
uses cell-aware keyboard/mouse anchors and extracts complete graphemes, joining
soft wraps. Resize cancels selection/search and tries a nearby content anchor;
repeated prefixes can make that choice ambiguous. Alternate-screen switches
reset desktop view/copy/search state and use no-history storage.

Literal search has a 256-scalar query, 4,096-match cap and incremental work of at
most 16 rows/128 KiB per tick, resumable within large rows/cells. Streaming search
preserves soft-wrap matches and searches the retained snapshot when the query
is entered. Later output requires a new query/re-entry. Copy/paste text is capped
at 256 KiB. The clipboard service owns one worker with eight queued requests and
eight replies per client; foreground Wayland/X11 helpers have bounded I/O,
two-second deadlines, process-group cleanup and shared in-memory fallback.
Acquired clipboard ownership survives the copying window until replacement or
desktop shutdown. UI callbacks poll results; main joins cleanup after the loop.
Unix CrossTerm native text controls use AppCUI's thread-safe, bounded internal
text cache, shared with the terminal worker. They perform no graphical I/O and
cannot panic on a missing display. This is normal PTY/SSH operation; terminal
clipboard helpers are optional. Paste from the SSH client still arrives as a
terminal input event. Neither the internal cache nor optional remote graphical
helpers claim to manage the SSH client's operating-system clipboard.

LauncherManager loads, validates, saves and reloads on background workers.
Existing source paths remain attached to entries; stale drafts and duplicate
catalog identities stop Save before replacement. Same-directory synced temporary
files are atomically renamed; new files use atomic no-replace publication.
Explicit Reload matches stable IDs and leaves existing windows alive.
Diagnostics shares one read-only report between the CLI and a worker-backed
modal, with fatal configuration/Terminal errors and optional-feature warnings.

## File Transfer

The native File Transfer window owns a worker for the local/remote panes, saved
sites, and a single copy batch. F5 and cross-pane drops share the copy command.
A drop on a directory row keeps the source names inside the selected folder.
A drop from one regular file to another uses the destination row's exact name.
The worker in `src/runtime/transfer.rs` sends
listing and prompt events, coalesces per-file byte progress for the UI, and
tracks the total bytes copied in each batch. Network access and child
reaping run outside UI callbacks. After the UI exits, main drains transfer
workers. Workspace snapshots hold only the window identity and layout.

FTP uses SuppaFTP with passive binary transfers. Modern SSH runs the SFTP wire
protocol on system OpenSSH pipes. Legacy SSH uses a private multiplexed system
SSH connection, shell metadata commands, and one `scp -O` per regular file.
SSH askpass sends prompts over a socket in a private temporary directory.
The connect form passes an optional password to the initial SSH handshake.
The broker uses it once for a password challenge from the destination SSH
process. Jump-host challenges and passphrases go through the prompt dialog.
File Transfer writes directly to the destination. A failed or canceled copy
can leave a partial file. Saved sites are an independent,
atomically updated JSON file under the project configuration directory.

## Native application workers

Music Player's nonblocking audio callback captures recently played, post-volume
interleaved samples into a preallocated ring holding one FFT window. Capture uses
`try_lock`; contention skips visualization capture while audio continues. The
100 ms playback worker copies and drains the ring, releases its lock, then uses
Symphonia's FFT separately for each channel and combines channel power, preserving
opposite-phase stereo. FFT length is the next power of two covering 50 ms, capped
at 16,384 frames per channel. A Hann window and energy normalization feed 16
logarithmic bands from 40 Hz to min(16 kHz, Nyquist) with fixed −60–0 dB scaling.
Snapshots carry default-zero normalized levels and peaks, plus the analysis upper
frequency for accurate axis labels even when paused, stopped, or finished. Attack
is immediate; bars fall one full height in 250 ms and peaks in one second, using elapsed worker
time. Empty capture decays to silence. Transport changes clear captured history
and display state; a visualization revision preserves resets across coalesced
pause/resume. Closure silences the callback immediately and worker teardown clears
capture. Hidden/locked windows keep analysis running and poll current snapshots on
restore. The native music control paints theme-colored ASCII bars beneath wrapped
text, limits columns to two characters, and merges bands to fit narrow surfaces.
A rectangle using the theme's line color encloses the bars and peaks; labels sit
outside its bottom edge on the same logarithmic frequency axis up to the track's
analysis limit. Overlapping labels are omitted. Three bar rows, two border rows,
and a label row must fit after the text. The default player window uses 70% of
desktop height to leave space for the frame.

Preference > Background loads ASCII text through a latest-request worker, then
keeps the validated copy in the dialog draft until Save. Its read-only preview
uses AppCUI TextArea. Save is disabled during loading; Clear and Cancel discard
pending results without waiting for I/O. Regular-file reads and normalized art
are capped at 16 KiB; CRLF becomes LF and tabs expand to four-column stops.
The optional `ascii_background` preferences string defaults to empty for older
settings. Desktop `OnPaint` centers the saved text using the palette's desktop
text/background colors and clips it to the surface. Rendering does no I/O;
source files are not needed after saving. Color presets preserve the draft art.

`MyDesktop` owns one session-wide animation in
[desk_cat.rs](src/ui/desktop/desk_cat.rs). When `desk_cat_enabled` is set,
the 100 ms desktop timer advances it at most once every 300 ms. Desktop paint
draws the sprites over the wallpaper before AppCUI draws child windows.
The command palette and the exposed-wallpaper press hook share one toss action.

ASCII Paint owns a bounded `Document` (1–200 columns by 1–80 rows), with
row-major printable ASCII cells and explicit foreground/background RGB values.
Its original blank cell supplies erase/Clear colors. History retains 64 actions,
groups each mouse stroke, and compares dimensions/cells with a saved snapshot for
dirty state, including undo across a save. Explicit canvas resizing preserves the
top-left overlap and blank-fills expansion; history restores cropped cells and
dimensions. Window resizing affects only the viewport. A reserved footer displays
clickable size at the left and one-based cursor coordinates at the right. Palette
changes recolor the surrounding UI while cell RGB stays fixed.

`PaintWorker` accepts one immutable Open/Save/Export/ConvertImage operation at a
time; editing is frozen until completion. Version 1 TOML `.asciipaint` stores dimensions, the
original blank cell, and row-major cells, capped at 2 MiB. `.txt`/`.asc` imports
reuse background validation and bounded 16 KiB reads, CRLF normalization, and
four-column tab expansion, then enforce canvas dimensions. Imports are dirty and
untitled. Colorless exports preserve row padding and use LF; they do not update
the saved snapshot. Saves/exports use a same-directory temporary file and atomic
rename; failures retain the artwork and existing destination.

Image conversion reuses the image decoder and its regular-file, 32 MiB, 16 megapixel,
and orientation checks. It composites alpha onto black before sampling, fits chosen
cell bounds with 2:1 cell-height correction, and maps luminance to printable ASCII
density. Foreground can retain sampled RGB or use white for monochrome. Conversion
returns dirty untitled artwork only on success and uses the same unsaved-action
guard and modal reentry protection as other file actions.

The desktop keeps one Paint window and routes only `.asciipaint` files from File
Browser to it; existing text associations stay unchanged. Paint queues New,
Open, Close, and desktop Exit/Shutdown/Restart behind Save/Discard/Cancel.
A chosen save must succeed before continuation. Cancellation preserves other
apps. Pending prompts and results wait while hidden/locked; restoration uses the
launcher or Background windows. Desktop actions reveal and guard Paint and all Kanban boards sequentially before
closing other windows or issuing a system request. Approvals remain frozen until
every document approves; cancellation or failed saves release all holds without
closing any application.

Kanban uses stable globally unique IDs and ordered column/task vectors. Document
edits validate transactionally; defaults apply only to new boards. Version 1
`.kanban` TOML stores the board name, custom columns, next ID, task details, and
manual ordering. Regular-file reads use O_NONBLOCK and a 2 MiB limit. Saves sync a
same-directory temporary file and atomically replace the destination. One-operation
workers keep callbacks responsive and update document paths/saved snapshots only
on successful completion. Shared file leases reject conflicting Save As targets;
canonical aliases focus the existing window. Leases survive active worker jobs.

`KanbanWindow` queues New/Open requests for desktop polling. Board layout drives
both painting and hit testing; graphemes and widths come from the terminal core.
Drag edits commit only on valid release and cancel across focus, visibility,
locking and geometry changes. File work and document decisions freeze controls;
an updating flag rejects nested modal timer reentry. All board handles participate
in taskbar, workspace, tiling, palette and lock paths. Sessions persist saved
board paths only, never untitled boards or unsaved document snapshots.

Each Image Viewer and File Browser window owns a latest-request worker with one active job, one pending
request, and one result. New requests replace pending work and invalidate older
results. Closing cancels pending work without joining from a callback; worker
state is separate for each window instance. Image workers cache decoded pixels
and prepare only the visible region, compositing alpha before AppCUI's true-color
SmallBlocks renderer prepares a surface. PNG/JPEG/WebP/GIF/BMP decoders are the
only enabled image crate format features; image input is capped at 32 MiB,
dimensions at 16 million pixels, and decoder max_alloc configured to 128 MiB where supported. WebP chunk extents
and embedded frame dimensions are checked separately before decoder construction
because that decoder does not enforce the allocation option. Fit uses
half-cell pixel geometry; explicit zoom is 5–400%, while Fit may be smaller.
Viewport preparation is bounded to 2048 × 1024 character cells.

Disk Usage uses a latest-request worker and a replaceable progress snapshot.
The scanner pins directories, skips nested links and other devices, and
counts hard-linked data once. It limits traversal to 1,000,000 entries and
128 directory levels, marking affected subtrees incomplete. The flat tree
keeps raw name bytes and separate allocated and apparent size orders.
The UI lays out at most 512 tiles, accounting for terminal cell proportions.
Selection, mouse input and rendering use the same rectangles and list rows.
The folder picker takes a path or a bounded set of choices from the loaded
tree, avoiding synchronous filesystem enumeration in the dialog.
The desktop owns one window and restores its current folder from the saved
path, starting a new scan. File reveal passes the original directory and
filename back to File Browser, including a one-listing filter exception.

File Browser enumerates and sorts directories outside callbacks, then inserts up
to 256 entries per tick. A custom BrowserEntries control shares entries and selection
between the default responsive icon grid and Details; its row geometry drives
painting, hit testing, keyboard navigation, scrolling, and selection reveal.
It owns context menus and invalidates targets on navigation/resize/closure.
The File information menu action and Alt+Enter queue an entry snapshot for
BrowserWindow's timer to show in a read-only, scrollable FileInformationDialog.
It uses the name/path/kind/size/modified values already collected by the directory
worker, without new filesystem I/O in callbacks; Refresh obtains updated metadata.
BrowserWindow queues typed BrowserAction requests (Open/OpenWith/OpenTerminal/Analyze)
for the desktop timer. The scrollable desktop OpenWithDialog uses stable AppId
values and labels compatible native viewers separately from every external shortcut.
Original PathBuf values drive navigation and document
arguments; lossy text is used only for labels and the editable path display.
Saved Open with associations in preferences take precedence and refer to stable
application identities; unavailable saved choices report an error. Otherwise the
desktop routes case-insensitive MP3/WAV/FLAC/OGG extensions to Music Player,
supported images to Image Viewer, PDFs to PDF Reader, `.asciipaint` to ASCII Paint, `.kanban` to Kanban, and other files to the
configured Text editor. Audio opens preserve the original OS path and reuse and
restore the native player; its worker loads and starts the selected track.
Open with external choices and browser terminals use independent tracked terminal
handles rather than the shortcut singleton map. TuiWindow's LaunchContext binds a
selected file and parent, or a selected folder, before byte-preserving template
expansion; the file is appended only when no FILE_PATH template exists. These
contexts set the child directory through virtual-terminal's current_dir API,
without changing the desktop process directory. Default and document constructors
retain their existing picker and append behavior. ProcessGuard owns cleanup for
all terminal instances, including these launches and asynchronous launch failures.

Browser mutations use one-operation background workers with bounded channels,
progress counters and cancellation. Same-filesystem rename/move uses Linux
`renameat2(RENAME_NOREPLACE)`. Copy/cross-filesystem move stages completed content
beside the destination before publication; confirmed file/symlink replacements
carry identity snapshots and recoverable backups. Existing destination directories
are rejected. Pinned directory descriptors and no-follow reads prevent parent or
symlink replacement from redirecting publication/cleanup. Recursive limits are
100,000 entries and depth 128; special files are refused and symlinks copy as links.
Failed/incomplete operations retain sources or report recoverable paths. Only
basic rwx permissions are copied; timestamps, ownership, ACLs, xattrs and hardlink
topology are not preserved. Trash writes FreeDesktop restore metadata in the
owner-checked user Trash and refuses cross-filesystem moves without permanent
fallback. Linux /proc/self/fd and renameat2 are required.

The browser marks entries by their listing index and clears marks when it
applies a new listing. A batch queues up to 1,000 items through the same
single-operation worker, retaining completed work and stopping when an item
fails, needs attention, or is canceled. Source fingerprints from the listing
prevent a delayed item from mutating a replacement file. Hidden batches
advance through successful items and defer prompts and results until visible.
Recursive filename search reuses the latest-request listing worker with cooperative cancellation and bounded
depth, traversal, and result counts. It scans anchored directory descriptors
and skips symlinked directories. Search and Trash are transient views.

The Trash view reads the per-user Trash's owned, bounded metadata and pairs it
with payloads, keeping exact decoded Unix path bytes. Restore revalidates the
selected pair and uses no-replace rename into an existing, anchored original
parent directory. It removes the matching metadata only after publication.

A bounded coalescing state worker reads/writes last location, view, hidden toggle,
512-byte filter and up to 64 favorites. Browser state is capped at 128 KiB and
stores exact Unix path bytes, with 4,096-byte path limits. Saves use synced,
atomic mode-0600 files; close drains the final accepted state save outside UI
callbacks. Reads reject symlinks and nonregular or unowned files without blocking
on FIFOs. After the UI exits, main cancels and joins file-operation workers before
draining state saves, so normal exit waits for mutation rollback and staging
cleanup. Malformed initial state disables writes for that window and displays
an error. Native windows and all tracked terminal instances participate in
arrangement, palette updates, Terminal Lock visibility snapshots, and desktop shutdown.

Native app dialogs and terminal launch errors wait until the window is visible,
including after Terminal Lock.

The desktop owns a shared in-memory activity log. File Browser polls mutation
outcomes while hidden and records one result per operation or batch. Prompts
and file-list refreshes wait until the browser has focus. The AI actor publishes
brief outcomes when a request starts unsuccessfully or reaches a terminal state,
independent of transcript polling and current chat selection. The activity log
retains the newest 64 entries and the dialog acknowledges the entries it reads.
Terminal Lock hides the desktop indicator and prevents opening the view.

PDF Reader uses `PdfWorker` around the latest-request queue, retaining a join
handle for shutdown after AppCUI releases its controls. Poppler's `pdfinfo` and
`pdftoppm` must be installed on PATH. A regular file is copied into an anonymous
Linux memfd capped at 64 MiB; helpers read that snapshot through stdin, so paths
are never interpolated into commands. Each helper has a 15-second timeout,
bounded stdout/stderr pipes, and kill/wait cleanup on failure or cancellation.
Only one page raster (at most 2048 pixels per edge) is cached. The existing
image renderer prepares its viewport; `Zoom::FitScale` applies 25–1600% relative
to Fit without changing Image Viewer's absolute zoom limits. File Browser routes
case-insensitive `.pdf` extensions to the reader. Errors render inside its window.

The three native games share `GameWindow` and `GameControl`, with one instance per
`GameKind` and deterministic rules in private modules. They do no I/O and spawn
no workers or child processes. Snake uses a 140 ms timer, pauses on focus loss,
hiding, locking, or insufficient space, and resumes only on Space/P. Puzzle games
advance only on input. Game windows are bounded to the available desktop on
launch and terminal resize. Fixed board geometry survives resize; small windows show
a prompt and ignore game input. Minesweeper plants ten mines after the first
reveal, excluding that cell and its neighbors. Scores and boards live only for
the window's lifetime.

The taskbar projects tracked terminal, native, document, and Help windows. It
shows visible instances and groups them under Apps when necessary. Hiding a
window retains it for Application > Background windows; closing unregisters its
popup and removes its app-bar item. Overflow lists paginate beyond100 entries
to stay within AppCUI keyboard navigation bounds.

## Native AI Chat

`config::ai` owns provider identities, AI preferences, redacted zeroizing API
keys, and the independent `AiSettingsStore`. AI Chat Settings is a native app
dialog with its own worker for loading/saving `ai.toml` and a separate writer
lock. It has Keep/Replace/Remove key actions, private atomic writes, sanitized
errors and stale-save protection. System Preferences retains its original five
tabs and has no AI model or credential state. Legacy `[ai]` settings are copied
to the separate file before removal; system saves preserve unimported legacy
data without validating it. Shortcut discovery excludes both settings files.

`runtime::ai::ChatService` owns a bounded command queue and coalesced versioned
snapshots. Its worker owns local history and an asynchronous HTTP generation;
AppCUI only polls snapshots and submits commands. AI configuration is loaded
by the chat worker before creating the first conversation; snapshots expose only
model defaults, never keys. The AI window applies its own Settings results
directly to that service, with no desktop preferences event. The actor runs while windows
are hidden/locked. Provider adapters encode OpenAI Responses, Claude Messages,
and Gemini streaming requests, with one incremental SSE decoder. Keys use only
authentication headers; errors avoid raw request/response bodies. Attachments use
immutable private local copies and provider-native inline request parts.

`ui::native::ai_chat` provides the singleton window, transcript scroll anchoring,
composer, provider/model controls and conversation/attachment selectors. The
composer is polled because AppCUI exposes no TextArea change event; Send and close
guards capture its latest value explicitly. The desktop tracks AI Chat through
menus, taskbar, workspaces, theme and Terminal Lock. Close/Exit/Power guards await
a runtime flush acknowledgement, with Retry/Discard/Cancel on storage failure.
Main joins tracked AI workers after the UI releases controls.

History is versioned JSON under ProjectDirs state_dir/data_local_dir fallback,
`ai/chats/<generated-id>`, separate from shortcut discovery. A nonblocking writer
lease makes other instances read-only. Restored streaming answers become
Interrupted; no generation starts on startup. No hosted analysis tools, local
converters, custom provider endpoints or implicit command execution are enabled.
