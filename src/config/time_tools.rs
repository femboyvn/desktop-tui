use crate::runtime::latest::LatestWorker;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ClockFace { #[default] Classic, Minimal, Plain, SevenSegment }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CalendarView { Day, Week, #[default] Month, Year }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct TimeTools { pub face: ClockFace, pub view: CalendarView }

struct Writer {
    worker: LatestWorker<TimeTools, Result<()>>,
    thread: JoinHandle<()>,
}

#[derive(Default)]
pub(crate) struct TimeChoices {
    current: Cell<TimeTools>,
    writer: RefCell<Option<Writer>>,
}

impl TimeChoices {
    /// Load once before entering the UI. Windows share the in-memory choices.
    pub fn open(path: PathBuf) -> Result<Self> {
        let text = super::state_file::read(&path, 4096)?;
        let choices = text.as_deref().map(toml::from_str).transpose()?.unwrap_or_default();
        let (worker, thread) = LatestWorker::new_tracked(move |choices: TimeTools| {
            super::state_file::write(&path, &toml::to_string(&choices)?)
        })?;
        Ok(Self { current: Cell::new(choices), writer: RefCell::new(Some(Writer { worker, thread })) })
    }

    pub fn get(&self) -> TimeTools { self.current.get() }
    pub fn set(&self, choices: TimeTools) {
        if self.current.replace(choices) != choices && let Some(writer) = self.writer.borrow_mut().as_mut() {
            writer.worker.submit(choices);
        }
    }

    pub fn save_error(&self) -> Option<anyhow::Error> {
        self.writer.borrow_mut().as_mut()?.worker.poll()?.err()
    }

    /// Called after the event loop, including when the last selector event
    /// arrived after the desktop's final timer tick.
    pub fn finish(&self) -> Result<()> {
        if let Some(mut writer) = self.writer.take() {
            writer.worker.drain();
            writer.thread.join().map_err(|_| anyhow::anyhow!("Clock and calendar state worker stopped unexpectedly"))?;
            writer.worker.poll().transpose().context("Cannot save clock and calendar choices")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    #[test]
    fn time_tools_drain_the_latest_face_and_view_on_exit() {
        let dir = TestDir::new();
        let path = dir.path().join("state/time-tools.toml");
        let choices = TimeChoices::open(path.clone()).unwrap();
        assert_eq!(choices.get(), TimeTools { face: ClockFace::Classic, view: CalendarView::Month });
        assert!(!path.exists());
        choices.set(TimeTools { face: ClockFace::Minimal, view: CalendarView::Day });
        let last = TimeTools { face: ClockFace::SevenSegment, view: CalendarView::Year };
        choices.set(last);
        choices.finish().unwrap();
        let reopened = TimeChoices::open(path).unwrap();
        assert_eq!(reopened.get(), last);
        reopened.finish().unwrap();
    }

    #[test]
    fn invalid_time_tools_state_is_preserved() {
        let dir = TestDir::new();
        let path = dir.path().join("time-tools.toml");
        std::fs::write(&path, "face = 'unknown'").unwrap();
        assert!(TimeChoices::open(path.clone()).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "face = 'unknown'");
    }
}
