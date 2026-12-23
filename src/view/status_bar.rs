use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

use super::draw::{put, width, DIM, ERROR};
use crate::app::Status;

/// Key hints, wrapped over as many lines as they need, above one line of status
pub struct StatusBarWidget<'a> {
    pub keybinds: &'a [(&'static str, &'static str)],
    pub status: Option<&'a Status>,
    /// Shown when there is no status
    pub notice: Option<&'a str>,
    pub has_changes: bool,
}

impl StatusBarWidget<'_> {
    fn hint_lines(&self, max: u16) -> Vec<Line<'static>> {
        let key = Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD);
        let mut lines = vec![Line::default()];
        for (name, action) in self.keybinds {
            let hint = [Span::styled(format!("[{name}]"), key), Span::raw(format!("{action} "))];
            let hint_width: usize = hint.iter().map(Span::width).sum();
            // The trailing space may hang over the edge
            if lines.last().is_some_and(|l| l.width() + hint_width > usize::from(max) + 1) {
                lines.push(Line::default());
            }
            lines.last_mut().expect("never empty").spans.extend(hint);
        }
        lines
    }

    pub fn height(&self, width: u16) -> u16 {
        self.hint_lines(width.saturating_sub(2)).len() as u16 + 1
    }
}

impl Widget for StatusBarWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let lines = self.hint_lines(area.width.saturating_sub(2));
        let status_row = lines.len() as u16;
        for (line, row) in lines.iter().zip(area.rows()) {
            if row.width > 2 {
                buf.set_line(row.x + 1, row.y, line, row.width - 2);
            }
        }

        let mut x = 1;
        if self.has_changes {
            let marker = "[Modified]";
            put(buf, area, x, status_row, marker, Style::default().fg(Color::Cyan));
            x += width(marker) as u16 + 1;
        }
        let (text, style) = match (self.status, self.notice) {
            (Some(Status::Error(text)), _) => (text.as_str(), ERROR),
            (Some(Status::Info(text)), _) => (text.as_str(), Style::default().fg(Color::Green)),
            (None, Some(notice)) => (notice, Style::default().fg(Color::Yellow)),
            (None, None) => ("", DIM),
        };
        put(buf, area, x, status_row, text, style);
    }
}
