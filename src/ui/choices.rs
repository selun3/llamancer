use super::{regions, viewport, Palette};
use crate::{app::App, settings::Field};
use ratatui::{
    layout::{Position, Rect},
    style::Modifier,
    text::Line,
    widgets::{Clear, Paragraph},
    Frame,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    Library,
    Discover,
    Downloads,
    Server,
    Settings,
    Projects,
    NewProject,
    Backends,
    Setup,
    Scan,
    Providers,
    Storage,
    Help,
}

impl PaletteAction {
    pub const ALL: &'static [Self] = &[
        Self::Library,
        Self::Discover,
        Self::Downloads,
        Self::Server,
        Self::Settings,
        Self::Projects,
        Self::NewProject,
        Self::Backends,
        Self::Setup,
        Self::Scan,
        Self::Providers,
        Self::Storage,
        Self::Help,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Library => "Go to Library",
            Self::Discover => "Discover models",
            Self::Downloads => "Go to Downloads",
            Self::Server => "Go to Server",
            Self::Settings => "Go to Settings",
            Self::Projects => "Select project",
            Self::NewProject => "Create new project…",
            Self::Backends => "Open Backend Manager",
            Self::Setup => "Open guided setup",
            Self::Scan => "Refresh model index",
            Self::Providers => "Settings: Providers / API keys",
            Self::Storage => "Settings: Storage",
            Self::Help => "Show keyboard shortcuts",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|action| action.label() == label)
    }
}

fn palette_matches(query: &str) -> Vec<String> {
    let query = query.to_lowercase();
    PaletteAction::ALL
        .iter()
        .map(|action| action.label())
        .filter(|label| {
            let label = label.to_lowercase();
            query.split_whitespace().all(|word| label.contains(word))
        })
        .map(str::to_owned)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sort,
    Filters,
    Author,
    License,
    Quant,
    Setting(Field),
    Context(bool),
    Category,
    Thinking,
    Sampler,
    RetryFresh,
    ClearHistory,
    CommandPalette,
}
pub struct Picker {
    pub kind: Kind,
    pub cursor: usize,
    pub options: Vec<String>,
    pub query: String,
}
impl Picker {
    pub fn new(kind: Kind, app: &App) -> Self {
        use Kind::*;
        let thinking_choices = app
            .launch_menu
            .as_ref()
            .map(|g| {
                crate::models::profile::thinking_options(g)
                    .iter()
                    .map(|v| crate::models::profile::thinking_label(*v))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let palette: Vec<_> = PaletteAction::ALL
            .iter()
            .map(|action| action.label())
            .collect();
        let choices: &[&str] = match kind {
            CommandPalette => &palette,
            Sort if app.discovery.repo.is_some() => &[
                "Balanced Q4/Q5 first",
                "Smallest first",
                "Largest first",
                "Name A-Z",
            ],
            Sort => &[
                "Most downloaded",
                "Trending",
                "Newest",
                "Recently updated",
                "Most liked",
            ],
            Filters if app.discovery.repo.is_some() => &["Quantization"],
            Filters => &["Quantization", "Publisher", "License", "Clear all filters"],
            Author => &[
                "Any publisher",
                "unsloth",
                "bartowski",
                "lmstudio-community",
                "DavidAU",
                "ggml-org",
            ],
            License => &[
                "Any license",
                "apache-2.0",
                "mit",
                "llama3",
                "gemma",
                "other",
            ],
            Quant => &[
                "Any quantization",
                "Q4_K_M",
                "Q5_K_M",
                "Q6_K",
                "Q8_0",
                "IQ3_S",
                "UD-Q4_K_XL",
                "BF16",
            ],
            Setting(f) => f.choices(),
            Thinking => &thinking_choices,
            ClearHistory => &[
                "Cancel",
                "Clear completed history (keep files)",
                "Clear failed history (keep partials)",
                "Clear selected terminal job (keep files)",
            ],
            RetryFresh => &[
                "Cancel (keep partial)",
                "Preserve failed partials and retry fresh",
            ],
            Sampler => &[
                "Use recommended defaults",
                "Use backend defaults",
                "Reset custom sampling overrides",
            ],
            Category => &[
                "Storage",
                "Inference",
                "Agent",
                "Providers",
                "Workspace",
                "Appearance",
            ],
            Context(_) => &[
                "auto",
                "8192",
                "16384",
                "32768",
                "65536",
                "131072",
                "262144",
                "Custom value…",
            ],
        };
        let selected = match kind {
            Sort if app.discovery.repo.is_some() => app.discovery.variant_sort.label().to_owned(),
            Sort => app.discovery.ranking.label().to_owned(),
            Setting(f) => f.initial(&app.config),
            Category => Field::ALL[app.setting].category().into(),
            Thinking => crate::models::profile::thinking_label(
                app.launch_menu
                    .as_ref()
                    .and_then(|g| {
                        app.config
                            .profiles
                            .get(&crate::models::library::identity(g))
                    })
                    .and_then(|p| p.agent_thinking),
            )
            .into(),
            Sampler => {
                if app
                    .launch_menu
                    .as_ref()
                    .and_then(|g| {
                        app.config
                            .profiles
                            .get(&crate::models::library::identity(g))
                    })
                    .is_some_and(|p| p.backend_defaults)
                {
                    "Use backend defaults".into()
                } else {
                    "Use recommended defaults".into()
                }
            }
            Context(global) => if global {
                app.config.default_context
            } else {
                app.launch_menu
                    .as_ref()
                    .and_then(|g| app.config.effective_profile(g).engine.context_size)
            }
            .map(|n| n.to_string())
            .unwrap_or_else(|| "auto".into()),
            Author | License | Quant => {
                let prefix = match kind {
                    Author => "author:",
                    License => "license:",
                    _ => "quant:",
                };
                if kind == Quant && app.discovery.repo.is_some() {
                    app.discovery.variant_filter.clone()
                } else {
                    app.discovery
                        .query
                        .split_whitespace()
                        .find_map(|w| w.strip_prefix(prefix))
                        .unwrap_or("")
                        .to_owned()
                }
            }
            _ => String::new(),
        };
        Self {
            kind,
            cursor: choices
                .iter()
                .position(|v| v.eq_ignore_ascii_case(&selected))
                .unwrap_or(0),
            options: choices.iter().map(|s| s.to_string()).collect(),
            query: String::new(),
        }
    }
    pub fn update_palette(&mut self) {
        if self.kind == Kind::CommandPalette {
            self.options = palette_matches(&self.query);
            self.cursor = 0;
        }
    }
    fn title(&self) -> &'static str {
        match self.kind {
            Kind::Sort => "Sort by",
            Kind::Filters => "Filter models",
            Kind::Author => "Publisher",
            Kind::License => "License",
            Kind::Quant => "Quantization (repository variants)",
            Kind::Setting(_) => "Choose a value",
            Kind::Context(_) => "Context size (tokens)",
            Kind::Category => "Settings category",
            Kind::Thinking => "Reasoning effort",
            Kind::Sampler => "Sampling defaults",
            Kind::RetryFresh => "Keep old bytes; download again?",
            Kind::ClearHistory => "Clear download history?",
            Kind::CommandPalette => "Command palette · Ctrl+K",
        }
    }
}
fn area(screen: Rect) -> Rect {
    let body = regions(screen)[2];
    let w = body.width.min(62);
    let h = body.height.min(15);
    Rect::new(
        body.x + (body.width - w) / 2,
        body.y + (body.height - h) / 2,
        w,
        h,
    )
}
pub fn hit(screen: Rect, app: &App, x: u16, y: u16) -> Option<usize> {
    let p = app.picker.as_ref()?;
    let rect = area(screen);
    if rect.width < 3 || rect.height < 4 {
        return None;
    }
    let extra = u16::from(p.kind == Kind::CommandPalette);
    if rect.height < 4 + extra {
        return None;
    }
    let (offset, capacity) = viewport(p.cursor, rect.height, 3 + extra);
    let pos = Position::new(x, y);
    let rows = Rect::new(
        rect.x + 1,
        rect.y + 1 + extra,
        rect.width - 2,
        rect.height - 3 - extra,
    );
    if !rows.contains(pos) {
        return None;
    }
    let i = offset + usize::from(y - rows.y);
    (i < offset + capacity && i < p.options.len()).then_some(i)
}
pub(super) fn draw(f: &mut Frame, app: &App, p: &Palette) {
    let Some(picker) = &app.picker else {
        return;
    };
    let r = area(f.area());
    f.render_widget(Clear, r);
    f.render_widget(p.panel(format!(" {} ", picker.title())).style(p.base), r);
    if r.width < 3 || r.height < 4 {
        return;
    }
    let extra = u16::from(picker.kind == Kind::CommandPalette);
    if r.height < 4 + extra {
        return;
    }
    if extra > 0 {
        f.render_widget(
            Paragraph::new(format!("Search: {}▏", super::safe(&picker.query))).style(p.selected),
            Rect::new(r.x + 1, r.y + 1, r.width - 2, 1),
        );
        if picker.options.is_empty() {
            f.render_widget(
                Paragraph::new("No matching commands").style(p.dim),
                Rect::new(r.x + 1, r.y + 2, r.width - 2, 1),
            );
        }
    }
    let (offset, capacity) = viewport(picker.cursor, r.height, 3 + extra);
    for (n, (i, value)) in picker
        .options
        .iter()
        .enumerate()
        .skip(offset)
        .take(capacity)
        .enumerate()
    {
        let selected = i == picker.cursor;
        let row = Rect::new(r.x + 1, r.y + 1 + extra + n as u16, r.width - 2, 1);
        f.render_widget(
            Paragraph::new(format!(
                "{} {}",
                if selected { "›" } else { " " },
                super::safe(value)
            ))
            .style(if selected {
                p.selected.add_modifier(Modifier::BOLD)
            } else {
                p.base
            }),
            row,
        );
    }
    f.render_widget(
        Paragraph::new(Line::styled(" Click / Enter select · Esc cancel", p.dim)),
        Rect::new(r.x + 1, r.bottom() - 2, r.width - 2, 1),
    );
}

#[cfg(test)]
mod palette_tests {
    use super::*;
    #[test]
    fn search_is_case_insensitive_and_all_words_match() {
        assert_eq!(
            palette_matches("API provider"),
            vec!["Settings: Providers / API keys"]
        );
        assert_eq!(palette_matches("NEW project"), vec!["Create new project…"]);
        assert!(palette_matches("nonexistent").is_empty());
        for action in PaletteAction::ALL {
            assert_eq!(PaletteAction::from_label(action.label()), Some(*action));
        }
    }
}
