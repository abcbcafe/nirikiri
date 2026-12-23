use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
};

use super::draw::{put, width, DIM};
use crate::category::Category;

/// Tab bar showing available settings categories with function key shortcuts
pub struct TabBarWidget<'a> {
    pub current: Category,
    /// Categories to mark as having unsaved changes
    pub unsaved: &'a [Category],
    /// The config file being edited
    pub path: &'a str,
}

impl Widget for TabBarWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        put(buf, area, 0, 0, &"─".repeat(area.width.into()), DIM);

        // Leave out the key names rather than a whole tab when space is tight
        let label = |category: &Category, long: bool| {
            let marker = if self.unsaved.contains(category) { "*" } else { "" };
            let name = category.name();
            if long {
                format!(" [F{}] {name}{marker} ", category.function_key())
            } else {
                format!(" {name}{marker} ")
            }
        };
        let total = |long| -> usize {
            Category::all().iter().map(|c| width(&label(c, long)) + 1).sum()
        };
        let long = total(true) <= area.width.into();

        let mut x = 0;
        for category in Category::all() {
            let text = label(category, long);
            let style = if *category == self.current {
                Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD)
            } else if self.unsaved.contains(category) {
                Style::default().fg(Color::Cyan)
            } else {
                Style::default().fg(Color::Gray)
            };
            put(buf, area, x, 0, &text, style);
            x += width(&text) as u16 + 1;
        }

        let path = format!(" {} ", self.path);
        let path_width = width(&path) as u16;
        if x + path_width < area.width {
            put(buf, area, area.width - path_width, 0, &path, DIM);
        }
    }
}
