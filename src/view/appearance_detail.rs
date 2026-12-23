use ratatui::{
    buffer::Buffer,
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Widget},
};

use super::appearance_list::toggle;
use super::draw::{parse_hex_color, put, wrap, DIM, LABEL, VALUE};
use crate::model::{
    AppearanceField, AppearanceListItem, AppearanceSection, AppearanceViewModel, ColorValue,
    FieldValue,
};

/// Widget for displaying details of the selected appearance setting
pub struct AppearanceDetailWidget<'a> {
    view_model: &'a AppearanceViewModel,
}

impl<'a> AppearanceDetailWidget<'a> {
    pub fn new(view_model: &'a AppearanceViewModel) -> Self {
        Self { view_model }
    }
}

const HINT: Style = DIM.add_modifier(Modifier::ITALIC);

impl Widget for AppearanceDetailWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let block = Block::default().borders(Borders::ALL).border_style(DIM).title(" Details ");
        let inner = block.inner(area).inner(Margin::new(1, 0));
        block.render(area, buf);

        match self.view_model.selected_item() {
            Some(AppearanceListItem::SectionHeader(section)) => render_section(buf, inner, section),
            Some(AppearanceListItem::Field(field)) => self.render_field(buf, inner, field),
            None => {}
        }
    }
}

/// Draw wrapped text and return the row after it
fn paragraph(buf: &mut Buffer, area: Rect, mut y: u16, text: &str, style: Style) -> u16 {
    for line in wrap(text, area.width.into()) {
        put(buf, area, 0, y, &line, style);
        y += 1;
    }
    y
}

fn render_section(buf: &mut Buffer, area: Rect, section: AppearanceSection) {
    let description = match section {
        AppearanceSection::General => "Gaps between windows, and when columns are centered.",
        AppearanceSection::FocusRing => {
            "A ring drawn around the focused window only, outside of the window."
        }
        AppearanceSection::Border => {
            "A border around every window. Unlike the focus ring, it takes up space."
        }
        AppearanceSection::Shadow => "Drop shadows behind windows.",
        AppearanceSection::Struts => {
            "Shrink the area for windows, like panels do. Works as outer gaps."
        }
    };
    put(buf, area, 0, 0, section.name(), LABEL);
    let y = paragraph(buf, area, 2, description, VALUE);
    paragraph(buf, area, y + 1, "Tab or Space: expand/collapse", HINT);
}

impl AppearanceDetailWidget<'_> {
    fn render_field(&self, buf: &mut Buffer, area: Rect, field: AppearanceField) {
        let modified = self.view_model.is_field_modified(field);

        put(buf, area, 0, 0, &format!("{}: {}", field.section().name(), field.name()), LABEL);
        let mut y = paragraph(buf, area, 2, field.description(), DIM) + 1;

        put(buf, area, 0, y, "Value:", LABEL);
        match self.view_model.value(field) {
            FieldValue::Boolean(on) => {
                let (text, style) = toggle(on);
                put(buf, area, 7, y, text, style);
            }
            FieldValue::Color(ColorValue::Solid(color)) => {
                if let Some(color) = parse_hex_color(&color) {
                    put(buf, area, 7, y, "    ", Style::default().bg(color));
                }
                put(buf, area, 12, y, &color, VALUE);
            }
            FieldValue::Color(ColorValue::Gradient { from, to, angle, relative_to, color_space }) => {
                put(buf, area, 7, y, "gradient", VALUE);
                for (name, color) in [("from:", &from), ("to:", &to)] {
                    y += 1;
                    put(buf, area, 2, y, name, DIM);
                    if let Some(color) = parse_hex_color(color) {
                        put(buf, area, 8, y, "  ", Style::default().bg(color));
                    }
                    put(buf, area, 11, y, color, VALUE);
                }
                let extras = [
                    angle.map(|a| format!("angle: {a}°")),
                    relative_to.map(|r| format!("relative to: {r}")),
                    color_space.map(|c| format!("in: {c}")),
                ];
                for extra in extras.into_iter().flatten() {
                    y += 1;
                    put(buf, area, 2, y, &extra, DIM);
                }
            }
            value => put(buf, area, 7, y, &value.to_string(), VALUE),
        }

        y += 1;
        if modified {
            let style = Style::default().fg(Color::Cyan).add_modifier(Modifier::ITALIC);
            put(buf, area, 0, y, "* Modified (unsaved)", style);
        } else if !self.view_model.settings.is_set(field) {
            put(buf, area, 0, y, "Not in your config; this is niri's default", HINT);
        }

        let hint = if field.is_color() {
            "Enter: edit"
        } else if field.number_range().is_some() {
            "+/-: adjust, Enter: edit"
        } else {
            "Space: change"
        };
        put(buf, area, 0, y + 2, hint, HINT);
    }
}
