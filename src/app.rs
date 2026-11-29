use crate::{
    config::Config,
    models::{
        group::Group,
        library::{self, Sort},
    },
    settings::Field,
};
pub const AGENT_TAB: usize = 5;
pub const TABS: [&str; 6] = [
    "Library",
    "Discover",
    "Downloads",
    "Server",
    "Settings",
    "Agent",
];

#[derive(Debug)]
pub struct AgentSession {
    pub pid: u32,
    pub agent: String,
    pub project: std::path::PathBuf,
    pub model_id: String,
    pub model_file: Option<String>,
    pub backend: String,
    pub device: String,
    pub generation: Option<u64>,
    pub started: std::time::Instant,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Next,
    Previous,
    Select(usize),
    ToggleHelp,
    Escape,
    Quit,
}
/// Observed milestones, not an estimate of weight-loading percentage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchStage {
    Preparing,
    WaitingForModel,
    CheckingTools,
    OpeningWindow,
}

#[derive(Debug)]
pub struct LaunchProgress {
    pub model: String,
    pub backend: String,
    pub agent: String,
    pub started: std::time::Instant,
    pub stage: LaunchStage,
}

impl LaunchStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Preparing => "Preparing backend / starting server",
            Self::WaitingForModel => "Waiting for model readiness",
            Self::CheckingTools => "Checking tool compatibility",
            Self::OpeningWindow => "Opening agent window",
        }
    }
    /// Indeterminate motion; never claim a percentage without backend evidence.
    pub fn pulse(self, frame: usize, width: usize) -> String {
        let width = width.clamp(1, 40);
        let head = frame % width;
        (0..width)
            .map(|i| {
                if (head + width - i) % width < width.min(3) {
                    '━'
                } else {
                    '─'
                }
            })
            .collect()
    }
}

#[derive(Default)]
pub struct App {
    pub tab: usize,
    pub nerd_available: bool,
    pub activity_frame: usize,
    pub backend_open: bool,
    pub benchmark_open: bool,
    pub setup_open: bool,
    pub setup_cursor: usize,
    pub backend_cursor: usize,
    pub backend_version: usize,
    pub backend_confirmation: Option<char>,
    pub backend_busy: bool,
    pub backend_hardware: String,
    pub backend_status: String,
    pub backend_progress: Option<(u64, u64)>,
    pub backend_root: Option<std::path::PathBuf>,
    pub help: bool,
    pub quit: bool,
    pub config: Config,
    pub setting: usize,
    pub picker: Option<crate::ui::choices::Picker>,
    pub projects: Option<Vec<std::path::PathBuf>>,
    pub new_project: Option<String>,
    pub folder_browsing: bool,
    pub download_destination: Option<crate::downloads::DestinationChoice>,
    pub project_cursor: usize,
    pub project_return: Option<Group>,
    pub edit: Option<(Field, String)>,
    pub notice: String,
    pub hub_connection_busy: bool,
    pub hub_connection_status: Option<crate::huggingface::ConnectionStatus>,
    pub scanning: bool,
    pub candidates: Vec<Group>,
    pub invalid: Vec<(std::path::PathBuf, std::io::ErrorKind)>,
    pub show_invalid: bool,
    pub invalid_cursor: usize,
    pub invalid_total: usize,
    pub quarantine_confirmation: Option<bool>,
    pub purge_confirmation: bool,
    pub hide_confirmation: Option<std::path::PathBuf>,
    pub model_cursor: usize,
    pub details: bool,
    pub launch_menu: Option<Group>,
    pub launch_cursor: usize,
    pub launch_advanced: bool,
    pub context_input: Option<String>,
    pub agent_sessions: Vec<AgentSession>,
    pub launching_agent: bool,
    pub launch_progress: Option<LaunchProgress>,
    pub probe_warning: Option<String>,
    pub inspector_scroll: u16,
    pub fit_report: Option<String>,
    pub query: String,
    pub searching: bool,
    pub only_favorites: bool,
    pub sort: Sort,
    pub profile_editor: Option<crate::models::profile::Editor>,
    pub server: crate::llama::session::Controller,
    pub resources: Option<crate::llama::telemetry::Sample>,
    pub discovery: crate::huggingface::discovery::Discovery,
    pub downloads: Option<crate::downloads::Controller>,
}
impl App {
    pub fn tab_count(&self) -> usize {
        AGENT_TAB + usize::from(!self.agent_sessions.is_empty())
    }

    pub fn close_agent_session(&mut self, pid: u32) {
        self.agent_sessions.retain(|session| session.pid != pid);
        if self.tab >= self.tab_count() {
            self.tab = 3;
        }
    }

    pub fn launch_order(&self) -> &'static [usize] {
        if self.launch_advanced {
            &[0, 1, 2, 3, 4, 7, 9, 8, 5, 6]
        } else {
            &[0, 1, 2, 3, 4, 7, 9, 8, 5]
        }
    }

    pub fn nerd_icons(&self) -> bool {
        self.config.icon_mode.enabled(self.nerd_available)
    }
    pub fn visible(&self) -> Vec<usize> {
        library::visible(
            &self.candidates,
            &self.query,
            &self.config.favorites,
            self.only_favorites,
            self.sort,
            &self.config.model_activity,
        )
    }
    pub fn selected(&self) -> Option<&Group> {
        self.visible()
            .get(self.model_cursor)
            .and_then(|&i| self.candidates.get(i))
    }
    pub fn clamp_cursor(&mut self) {
        self.model_cursor = self
            .model_cursor
            .min(self.visible().len().saturating_sub(1));
    }

    pub fn dispatch(&mut self, action: Action) {
        let previous = self.tab;
        let tab_count = self.tab_count();
        match action {
            Action::Next if !self.help => self.tab = (self.tab + 1) % tab_count,
            Action::Previous if !self.help => self.tab = (self.tab + tab_count - 1) % tab_count,
            Action::Select(index) if !self.help && index < tab_count => self.tab = index,
            Action::ToggleHelp => self.help = !self.help,
            Action::Escape if self.help => self.help = false,
            Action::Escape if self.show_invalid && self.tab == 0 => self.show_invalid = false,
            Action::Escape if self.details && self.tab == 0 => self.details = false,
            Action::Escape | Action::Quit => self.quit = true,
            _ => {}
        }
        if previous != self.tab {
            self.searching = false;
            self.discovery.editing = self.tab == 1 && !self.discovery.busy();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_wraps() {
        let mut app = App::default();
        app.dispatch(Action::Previous);
        assert_eq!(app.tab, 4);
        app.dispatch(Action::Next);
        assert_eq!(app.tab, 0);
    }
    #[test]
    fn entering_discover_focuses_search_and_leaving_clears_focus() {
        let mut app = App::default();
        app.dispatch(Action::Select(1));
        assert!(app.discovery.editing);
        app.dispatch(Action::Select(2));
        assert!(!app.discovery.editing);
        app.dispatch(Action::Previous);
        assert!(app.discovery.editing);
    }
    #[test]
    fn help_is_modal() {
        let mut app = App::default();
        app.dispatch(Action::ToggleHelp);
        app.dispatch(Action::Next);
        assert_eq!(app.tab, 0);
        app.dispatch(Action::Escape);
        assert!(!app.help && !app.quit);
        app.dispatch(Action::Escape);
        assert!(app.quit);
    }
}

#[cfg(test)]
mod launch_progress_tests {
    use super::*;

    #[test]
    fn progress_is_indeterminate_and_safe_at_small_widths() {
        for stage in [
            LaunchStage::Preparing,
            LaunchStage::WaitingForModel,
            LaunchStage::CheckingTools,
            LaunchStage::OpeningWindow,
        ] {
            assert!(!stage.label().is_empty());
            assert_eq!(stage.pulse(0, 0).chars().count(), 1);
            assert_eq!(stage.pulse(usize::MAX, 100).chars().count(), 40);
            assert_ne!(stage.pulse(0, 12), stage.pulse(1, 12));
            assert!(!stage.pulse(0, 12).contains('%'));
        }
    }
}
