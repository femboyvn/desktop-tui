mod image_viewer;
mod browser;
mod disk_usage;
pub(crate) use disk_usage::DiskUsageWindow;
mod file_transfer;
pub(crate) use file_transfer::TransferWindow;
mod music_player;
mod games;
mod pdf_reader;

pub(crate) use image_viewer::ImageWindow;
pub(crate) use browser::{BrowserWindow, BrowserAction, Reveal};
pub(crate) use music_player::MusicWindow;
pub(crate) use games::GameWindow;
pub(crate) use pdf_reader::PdfWindow;
pub(crate) use image_viewer::select_image;

mod ascii_paint;
pub(crate) use ascii_paint::PaintWindow;
pub(crate) mod kanban;
pub(crate) use kanban::{KanbanWindow,KanbanAction};

mod ai_chat;
pub(crate) use ai_chat::AiChatWindow;

mod ai_settings;

mod clock;
pub(crate) use clock::ClockWindow;
mod calendar;
pub(crate) use calendar::CalendarWindow;
