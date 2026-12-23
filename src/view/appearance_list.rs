use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Widget},
};

use super::draw::{parse_hex_color, put, scroll_arrows, DIM, FOCUSED, VALUE};
use crate::model::{
    AppearanceField, AppearanceListItem, AppearanceSection, AppearanceViewModel, ColorValue,
    FieldValue,
};

/// Column where values start, past the longest setting name
const VALUE_X: u16 = 27;

/// Widget for displaying the list of appearance settings with collapsible sections
pub struct AppearanceListWidget<'a> {
    view_model: &'a AppearanceViewModel,
    focused: bool,
}

impl<'a> AppearanceListWidget<'a> {
    pub fn new(view_model: &'a AppearanceViewModel, focused: bool) -> Self {
        Self { view_model, focused }
    }

    fn render_section(&self, buf: &mut Buffer, row: Rect, section: AppearanceSection, sel: bool) {
        let arrow = if self.view_model.collapsed_sections.contains(&section) { "▶" } else { "▼" };
        let indicator = if sel { ">" } else { " " };
        let style = match (sel, self.focused) {
            (true, true) => FOCUSED,
            (true, false) => VALUE.add_modifier(Modifier::BOLD),
            (false, _) => Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        };
        put(buf, row, 0, 0, &format!("{indicator} {arrow} {}", section.name()), style);
    }

    fn render_field(&self, buf: &mut Buffer, row: Rect, field: AppearanceField, sel: bool) {
        let modified = self.view_model.is_field_modified(field);
        let value = self.view_model.value(field);

        let style = match (sel, modified) {
            (true, _) if self.focused => FOCUSED,
            (true, _) => VALUE,
            (false, true) => Style::default().fg(Color::Cyan),
            (false, false) => Style::default().fg(Color::Gray),
        };
        // Values the config does not set stand back a little
        let is_set = modified || self.view_model.settings.is_set(field);
        let value_style = if is_set || sel { style } else { DIM };

        let indicator =
            format!("{}{}", if sel { ">" } else { " " }, if modified { "*" } else { " " });
        put(buf, row, 2, 0, &format!("{indicator}{}", field.name()), style);

        let x = VALUE_X.min(row.width / 2);
        let value_area = Rect { x: row.x + x, width: row.width - x, ..row };
        put(buf, value_area, 0, 0, &" ".repeat(value_area.width.into()), Style::default());
        match &value {
            FieldValue::Boolean(on) => {
                let (text, style) = toggle(*on);
                put(buf, value_area, 0, 0, text, style);
            }
            FieldValue::Color(color) => {
                let (first, text) = match color {
                    ColorValue::Solid(c) => (c, c.clone()),
                    ColorValue::Gradient { from, to, .. } => (from, format!("{from} → {to}")),
                };
                if let Some(color) = parse_hex_color(first) {
                    put(buf, value_area, 0, 0, "  ", Style::default().bg(color));
                }
                put(buf, value_area, 3, 0, &text, value_style);
            }
            FieldValue::Enum(e) => put(buf, value_area, 0, 0, &format!("◀ {e} ▶"), value_style),
            _ => put(buf, value_area, 0, 0, &value.to_string(), value_style),
        }
    }
}

/// How a switch looks
pub fn toggle(on: bool) -> (&'static str, Style) {
    if on {
        (" ON ", Style::default().fg(Color::Black).bg(Color::Green))
    } else {
        (" OFF ", Style::default().fg(Color::White).bg(Color::DarkGray))
    }
}

impl Widget for AppearanceListWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let vm = self.view_model;
        let items = vm.visible_items();

        let title = match vm.changes.len() {
            0 => " Appearance ".to_string(),
            n => format!(" Appearance *{n} modified "),
        };
        let border = if self.focused { Style::default().fg(Color::Cyan) } else { DIM };
        let block = Block::default().borders(Borders::ALL).border_style(border).title(title);
        let inner = block.inner(area);
        block.render(area, buf);

        for ((i, item), row) in items.iter().enumerate().skip(vm.scroll_offset).zip(inner.rows()) {
            let selected = i == vm.selected_index;
            match item {
                AppearanceListItem::SectionHeader(s) => self.render_section(buf, row, *s, selected),
                AppearanceListItem::Field(f) => self.render_field(buf, row, *f, selected),
            }
        }

        scroll_arrows(buf, inner, vm.scroll_offset, items.len());
    }
}
