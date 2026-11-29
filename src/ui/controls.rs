//! Shared visible button geometry for ordinary views.
use super::{content_regions, regions, Palette};
use crate::app::App;
use crossterm::event::KeyCode;
use ratatui::{layout::Rect, style::Modifier, text::Span, widgets::Paragraph, Frame};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Key(KeyCode),
    SubmitSearch,
    Pick(super::choices::Kind),
    SelectSetting(usize),
}
#[derive(Clone, Debug)]
struct Button {
    rect: Rect,
    label: String,
    command: Command,
    primary: bool,
}
fn visible(app: &App) -> bool {
    app.picker.is_none()
        && !app.help
        && !app.backend_open
        && !app.setup_open
        && !app.benchmark_open
        && app.projects.is_none()
        && app.new_project.is_none()
        && app.download_destination.is_none()
        && app.fit_report.is_none()
        && app.edit.is_none()
        && app.profile_editor.is_none()
        && app.launch_menu.is_none()
        && !app.launching_agent
        && app.quarantine_confirmation.is_none()
        && app.hide_confirmation.is_none()
        && !app.show_invalid
}
fn buttons(area: Rect, app: &App) -> Vec<Button> {
    use Command::{Key, Pick, SubmitSearch};
    use KeyCode::{Backspace, Char, Enter};
    if app.quarantine_confirmation.is_some() {
        let (body, _) = content_regions(regions(area)[2], app);
        let mut buttons = movement_buttons(body, app.quarantine_confirmation == Some(true));
        if app.purge_confirmation {
            if let Some(confirm) = buttons.get_mut(1) {
                confirm.label = "Delete forever".into();
            }
        }
        return buttons;
    }
    if app.folder_browsing || (!visible(app) && !(app.projects.is_some() && app.picker.is_none())) {
        return vec![];
    }
    let (body, _) = content_regions(regions(area)[2], app);
    let (dy, items): (u16, Vec<(String, Command)>) = match app.tab {
        _ if app.projects.is_some() => (
            1,
            vec![
                ("Select project".into(), Key(Enter)),
                ("Open folder".into(), Key(Char('o'))),
                ("Open root".into(), Key(Char('O'))),
                ("Back".into(), Key(KeyCode::Esc)),
            ],
        ),
        0 if app.selected().is_some() => (
            1,
            vec![
                (
                    if app.details {
                        "Back to models".into()
                    } else if app.selected().is_some_and(|g| {
                        app.downloads
                            .as_ref()
                            .is_some_and(|d| d.integrity_problem(g))
                    }) {
                        "Verify SHA-256".into()
                    } else {
                        "Run model".into()
                    },
                    Key(
                        if !app.details
                            && app.selected().is_some_and(|g| {
                                app.downloads
                                    .as_ref()
                                    .is_some_and(|d| d.integrity_problem(g))
                            })
                        {
                            Char('V')
                        } else {
                            Enter
                        },
                    ),
                ),
                ("Remove model".into(), Key(Char('t'))),
                ("Inspect".into(), Key(Char('j'))),
                ("Profile".into(), Key(Char('p'))),
                ("Refresh".into(), Key(Char('r'))),
                (format!("Sort: {}", app.sort.label()), Key(Char('s'))),
                (
                    if app.only_favorites {
                        "Show all".into()
                    } else {
                        "Favorites".into()
                    },
                    Key(Char('v')),
                ),
                ("Star model".into(), Key(Char('f'))),
                ("Hide model".into(), Key(Char('h'))),
            ],
        ),
        0 => (
            1,
            vec![
                ("Discover".into(), Key(Char('2'))),
                ("Setup".into(), Key(Char('G'))),
                ("Refresh".into(), Key(Char('r'))),
            ],
        ),
        1 if app.discovery.busy() => return vec![],
        1 if app.discovery.repo.is_some() => (
            3,
            vec![
                ("Download model".into(), Key(Enter)),
                ("Filter".into(), Pick(super::choices::Kind::Filters)),
                (
                    format!("Sort: {}", app.discovery.variant_sort.label()),
                    Pick(super::choices::Kind::Sort),
                ),
                ("Back".into(), Key(Backspace)),
            ],
        ),
        1 => (
            3,
            vec![
                ("Search".into(), SubmitSearch),
                ("Open".into(), Key(Enter)),
                ("Filters".into(), Pick(super::choices::Kind::Filters)),
                (
                    format!("Sort: {}", app.discovery.ranking.label()),
                    Pick(super::choices::Kind::Sort),
                ),
                ("Next page".into(), Key(Char('n'))),
            ],
        ),
        2 if app.downloads.is_some() => {
            let d = app.downloads.as_ref().unwrap();
            let groups = d.bundles();
            let selected = groups.get(d.bundle_cursor(&groups));
            let mut actions = Vec::new();
            if d.busy() {
                actions.push((
                    if d.audit_progress().is_some() {
                        "Cancel audit".into()
                    } else {
                        "Pause".into()
                    },
                    Key(Char('x')),
                ));
            } else if selected.is_some_and(|g| g.state == "Failed") {
                actions.push(("Retry / verify".into(), Key(Enter)));
                actions.push(("Retry fresh".into(), Key(Char('F'))));
            } else if selected.is_some_and(|g| matches!(g.state, "Queued" | "Paused")) {
                actions.push(("Resume model".into(), Key(Enter)));
            } else if selected.is_some_and(|g| matches!(g.state, "Complete" | "Integrity failed")) {
                actions.push(("Verify SHA-256".into(), Key(Char('V'))));
                actions.push(("Open Library".into(), Key(Char('1'))));
            } else if selected.is_some_and(|g| g.state == "Quarantined") {
                actions.push(("Restore model".into(), Key(Char('T'))));
            }
            if !d.busy() {
                actions.insert(0, ("Clear history".into(), Key(Char('c'))));
                if d.show_history || d.history_count() > 0 {
                    actions.insert(
                        1,
                        (
                            if d.show_history {
                                "Hide history".into()
                            } else {
                                "Show history".into()
                            },
                            Key(Char('H')),
                        ),
                    );
                }
            }
            if !d.busy()
                && selected.is_some_and(|g| matches!(g.state, "Quarantined" | "Purge pending"))
            {
                actions.insert(0, ("Purge forever".into(), Key(Char('D'))));
            }
            actions.push(("Discover".into(), Key(Char('2'))));
            if !d.busy()
                && d.queue
                    .items
                    .iter()
                    .any(|i| i.state == crate::downloads::State::Queued)
            {
                actions.push(("Run queue".into(), Key(Char('R'))));
            }
            if !d.busy()
                && selected.is_some_and(|g| {
                    g.indices.iter().all(|&i| {
                        d.queue.items[i].receipt.is_none()
                            && d.queue.items[i].integrity_error.is_none()
                    })
                })
            {
                actions.push(("Remove job".into(), Key(Char('z'))));
            }
            (2, actions)
        }
        3 if app.server.show_logs => (3, vec![("Back to server".into(), Key(Char('g')))]),
        3 => {
            let s = &app.server;
            let active = s.owns_server() || s.snapshot.is_some();
            if active {
                let mut v = vec![(
                    if s.owns_server() {
                        "Stop server".into()
                    } else {
                        "Disconnect".into()
                    },
                    Key(Char(if s.owns_server() { 'x' } else { 'D' })),
                )];
                if s.snapshot.as_ref().is_some_and(|x| x.router) {
                    let loaded = s
                        .selected()
                        .is_some_and(|m| matches!(m.state(), "loaded" | "sleeping"));
                    v.push((
                        if loaded {
                            "Unload model".into()
                        } else {
                            "Load model".into()
                        },
                        Key(Char(if loaded { 'u' } else { 'l' })),
                    ));
                }
                v.extend([
                    ("Open agent".into(), Key(Enter)),
                    ("Web UI".into(), Key(Char('w'))),
                    ("Project".into(), Key(Char('P'))),
                    ("Logs".into(), Key(Char('g'))),
                ]);
                (3, v)
            } else {
                (
                    3,
                    vec![
                        ("Connect".into(), Key(Char('r'))),
                        ("Start router".into(), Key(Char('s'))),
                        ("Backends".into(), Key(Char('B'))),
                        ("Setup".into(), Key(Char('G'))),
                    ],
                )
            }
        }
        4 if body.width < 66 => (
            1,
            vec![
                (
                    format!(
                        "Category: {}",
                        crate::settings::Field::ALL[app.setting].category()
                    ),
                    Pick(super::choices::Kind::Category),
                ),
                ("Edit".into(), Key(Enter)),
            ],
        ),
        4 => (
            1,
            [
                "Storage",
                "Inference",
                "Agent",
                "Providers",
                "Workspace",
                "Appearance",
            ]
            .iter()
            .map(|category| {
                let i = crate::settings::Field::ALL
                    .iter()
                    .position(|f| f.category() == *category)
                    .unwrap_or(0);
                ((*category).to_string(), Command::SelectSetting(i))
            })
            .collect(),
        ),
        _ => return vec![],
    };
    let mut items = items;
    if app
        .projects
        .as_ref()
        .and_then(|p| p.get(app.project_cursor))
        .is_some_and(|p| app.config.saved_project(p).is_some())
    {
        items.insert(1, ("Recall model".into(), Key(Char('r'))));
        items.insert(2, ("Restore profile".into(), Key(Char('R'))));
    }
    if app.tab == 4
        && app.projects.is_none()
        && crate::settings::Field::ALL[app.setting] == crate::settings::Field::HuggingFaceToken
    {
        items = vec![("Edit token".into(), Key(Enter))];
        if !app.hub_connection_busy {
            items.push(("Test connection".into(), Key(Char('t'))));
        }
        items.push(("Category".into(), Pick(super::choices::Kind::Category)));
    }
    if app.tab == 0
        && app.projects.is_none()
        && !app.details
        && app
            .config
            .project_dir
            .as_ref()
            .is_some_and(|project| app.config.saved_project(project).is_some())
    {
        items.insert(0, ("Reopen last model".into(), Key(Char('U'))));
    }
    if app.tab == 0
        && app.projects.is_none()
        && app.selected().is_some_and(|g| {
            app.downloads
                .as_ref()
                .is_some_and(|d| !d.busy() && d.can_verify_group(g))
        })
        && !items.iter().any(|(_, c)| *c == Key(Char('V')))
    {
        items.insert(1, ("Verify SHA-256".into(), Key(Char('V'))));
    }
    if app.tab == 4
        && app.projects.is_none()
        && matches!(
            crate::settings::Field::ALL[app.setting],
            crate::settings::Field::WorkspaceRoot | crate::settings::Field::ProjectDir
        )
    {
        items = vec![
            ("Browse folder".into(), Key(Char('O'))),
            ("Projects".into(), Key(Char('P'))),
            (
                "Category: Workspace".into(),
                Pick(super::choices::Kind::Category),
            ),
            ("Edit path".into(), Key(Enter)),
        ];
    }
    let y = body.y.saturating_add(dy);
    if body.width < 3 || y >= body.bottom().saturating_sub(1) {
        return vec![];
    }
    let mut x = body.x + 1;
    let end = body.right().saturating_sub(1);
    let mut out = vec![];
    for (i, (mut label, command)) in items.into_iter().enumerate() {
        if body.width < 75 {
            label = match label.as_str() {
                "Download model" => "Download".into(),
                "Resume model" => "Resume".into(),
                "Start router" => "Router".into(),
                "Stop server" => "Stop".into(),
                "Disconnect" => "Detach".into(),
                "Open agent" => "Agent".into(),
                "Unload model" => "Unload".into(),
                "Load model" => "Load".into(),
                "Back to models" => "Back".into(),
                "Remove model" => "Remove".into(),
                "Next page" => "Next".into(),
                "Verify SHA-256" => "Verify".into(),
                "Browse folder" => "Browse".into(),
                "Category: Workspace" => "Category".into(),
                "Select project" => "Select".into(),
                "Open folder" => "Open".into(),
                _ if label.starts_with("Sort:") => "Sort".into(),
                _ => label,
            };
        }
        let width = Span::raw(&label)
            .width()
            .saturating_add(4)
            .min(u16::MAX as usize) as u16;
        if x.saturating_add(width) > end {
            break;
        }
        out.push(Button {
            rect: Rect::new(x, y, width, 1),
            label,
            command,
            primary: if let Command::SelectSetting(n) = command {
                crate::settings::Field::ALL[n].category()
                    == crate::settings::Field::ALL[app.setting].category()
            } else {
                i == 0
            },
        });
        x = x.saturating_add(width + 1);
    }
    out
}
fn movement_buttons(body: Rect, restore: bool) -> Vec<Button> {
    if body.width < 32 || body.height < 8 {
        return Vec::new();
    }
    let y = body.bottom().saturating_sub(2);
    let x = body.x.saturating_add(1);
    vec![
        Button {
            rect: Rect::new(x, y, 12, 1),
            label: "Cancel".into(),
            command: Command::Key(KeyCode::Char('n')),
            primary: true,
        },
        Button {
            rect: Rect::new(x + 13, y, 17, 1),
            label: if restore { "Restore" } else { "Quarantine" }.into(),
            command: Command::Key(KeyCode::Char('y')),
            primary: false,
        },
    ]
}

pub fn hit(area: Rect, app: &App, x: u16, y: u16) -> Option<Command> {
    buttons(area, app)
        .iter()
        .find(|b| b.rect.contains(ratatui::layout::Position::new(x, y)))
        .map(|b| b.command)
}
pub(super) fn draw(f: &mut Frame, app: &App, p: &Palette) {
    let buttons = buttons(f.area(), app);
    let Some(first) = buttons.first() else {
        return;
    };
    let (body, _) = content_regions(regions(f.area())[2], app);
    let row = Rect::new(body.x + 1, first.rect.y, body.width.saturating_sub(2), 1);
    f.render_widget(
        Paragraph::new(" ".repeat(row.width as usize)).style(p.base),
        row,
    );
    for b in buttons {
        let style = if b.primary {
            p.brand
        } else {
            p.surface.add_modifier(Modifier::BOLD)
        };
        f.render_widget(
            Paragraph::new(format!("  {}  ", b.label)).style(style),
            b.rect,
        );
    }
}

#[cfg(test)]
mod movement_tests {
    use super::*;

    #[test]
    fn movement_buttons_are_explicit_and_cancel_is_primary() {
        let rect = Rect::new(0, 0, 80, 20);
        for restore in [false, true] {
            let buttons = movement_buttons(rect, restore);
            assert_eq!(buttons.len(), 2);
            assert!(buttons[0].primary);
            assert_eq!(buttons[0].command, Command::Key(KeyCode::Char('n')));
            assert_eq!(buttons[1].command, Command::Key(KeyCode::Char('y')));
            assert_eq!(
                buttons[1].label,
                if restore { "Restore" } else { "Quarantine" }
            );
            assert!(buttons[0].rect.right() < buttons[1].rect.x);
        }
        assert!(movement_buttons(Rect::new(0, 0, 20, 6), false).is_empty());
    }
}
