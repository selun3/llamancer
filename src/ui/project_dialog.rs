//! New-project modal. Rendering and pointer hit testing share the same geometry.
use super::{regions, safe, Palette};
use crate::app::App;
use crossterm::event::KeyCode;
use ratatui::{
    layout::{Position, Rect},
    text::Line,
    widgets::{Clear, Paragraph},
    Frame,
};

fn dialog(screen: Rect) -> Rect {
    let body = regions(screen)[2];
    let width = body.width.min(70);
    let height = body.height.min(10);
    Rect::new(
        body.x + (body.width - width) / 2,
        body.y + (body.height - height) / 2,
        width,
        height,
    )
}

fn buttons(rect: Rect) -> Option<[Rect; 2]> {
    if rect.width < 24 || rect.height < 7 {
        return None;
    }
    let x = rect.x + (rect.width - 22) / 2;
    let y = rect.bottom() - 2;
    Some([Rect::new(x, y, 10, 1), Rect::new(x + 12, y, 10, 1)])
}

pub(super) fn hit(screen: Rect, x: u16, y: u16) -> Option<KeyCode> {
    let [create, cancel] = buttons(dialog(screen))?;
    let position = Position::new(x, y);
    if create.contains(position) {
        Some(KeyCode::Enter)
    } else if cancel.contains(position) {
        Some(KeyCode::Esc)
    } else {
        None
    }
}

pub(super) fn draw(frame: &mut Frame, app: &App, p: &Palette) {
    let Some(name) = &app.new_project else {
        return;
    };
    let rect = dialog(frame.area());
    frame.render_widget(Clear, rect);
    let panel = p.panel(" New project ").style(p.base);
    let inner = panel.inner(rect);
    frame.render_widget(panel, rect);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let destination = app
        .config
        .workspace_root
        .as_ref()
        .map(|root| safe(&root.join(name.trim()).to_string_lossy()))
        .unwrap_or_else(|| "Workspace root not set".into());
    let display_name = format!("{}▏", safe(name));
    let rows = vec![
        Line::styled("Folder name", p.muted),
        Line::styled(
            super::clip(&display_name, usize::from(inner.width)),
            p.selected,
        ),
        Line::styled(format!("Destination: {destination}"), p.dim),
        Line::styled(safe(&app.notice), p.base.fg(p.orange)),
    ];
    let height = if buttons(rect).is_some() {
        inner.height.saturating_sub(1)
    } else {
        inner.height
    };
    frame.render_widget(
        Paragraph::new(rows).style(p.base),
        Rect::new(inner.x, inner.y, inner.width, height),
    );
    if let Some([create, cancel]) = buttons(rect) {
        frame.render_widget(Paragraph::new(" Create ").centered().style(p.brand), create);
        frame.render_widget(
            Paragraph::new(" Cancel ").centered().style(p.surface),
            cancel,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_hit_regions_match_dialog_geometry() {
        for screen in [Rect::new(0, 0, 80, 24), Rect::new(0, 0, 140, 40)] {
            let [create, cancel] = buttons(dialog(screen)).unwrap();
            assert_eq!(hit(screen, create.x, create.y), Some(KeyCode::Enter));
            assert_eq!(hit(screen, cancel.x, cancel.y), Some(KeyCode::Esc));
            assert_eq!(hit(screen, create.right(), create.y), None);
        }
        assert!(buttons(dialog(Rect::new(0, 0, 12, 5))).is_none());
    }
}
