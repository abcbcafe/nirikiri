use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

use super::draw::{
    dialog, dialog_footer, parse_hex_color, put, text_input, wrap, DIM, FOCUSED, VALUE,
};
use crate::model::{
    AppearanceEditMode, AppearanceEditor, ColorEditField, ColorEditState, TextInput,
};

/// Widget for editing an appearance setting in a modal dialog
pub struct AppearanceEditWidget<'a> {
    edit_mode: &'a AppearanceEditMode,
    error: Option<&'a str>,
}

impl<'a> AppearanceEditWidget<'a> {
    pub fn new(edit_mode: &'a AppearanceEditMode, error: Option<&'a str>) -> Self {
        Self { edit_mode, error }
    }
}

impl Widget for AppearanceEditWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let field = self.edit_mode.field;
        let title = format!(" {}: {} ", field.section().name(), field.name());

        match &self.edit_mode.editor {
            AppearanceEditor::Number(input) => {
                let inner = dialog(buf, area, &title, (56, 9));
                for (y, line) in wrap(field.description(), inner.width.into()).iter().enumerate() {
                    put(buf, inner, 0, y as u16, line, DIM);
                }
                let input_area = Rect { y: inner.y + 3, height: 1, ..inner };
                text_input(buf, input_area, input, true, "not set");
                dialog_footer(buf, inner, self.error, "Enter: OK  Esc: Cancel");
            }
            AppearanceEditor::Color(state) => {
                let height = if state.is_gradient { 11 } else { 8 };
                let inner = dialog(buf, area, &title, (62, height));
                render_color(buf, inner, state);
                let hint = if state.allows_gradient() {
                    "Tab/↑↓: Field  Space/←→: Change  Enter: OK  Esc: Cancel"
                } else {
                    "Enter: OK  Esc: Cancel"
                };
                dialog_footer(buf, inner, self.error, hint);
            }
        }
    }
}

const VALUE_X: u16 = 10;

fn render_color(buf: &mut Buffer, area: Rect, state: &ColorEditState) {
    let focused = |field| state.focused_field == field;
    let label = |buf: &mut Buffer, y: u16, text: &str, field: ColorEditField| {
        put(buf, area, 0, y, text, if focused(field) { FOCUSED } else { DIM });
    };
    let input = |buf: &mut Buffer, y: u16, input: &TextInput, field, example: &str| {
        let input_area = Rect {
            x: area.x + VALUE_X,
            y: area.y + y,
            width: area.width.saturating_sub(VALUE_X),
            height: 1,
        };
        text_input(buf, input_area, input, focused(field), example);
    };
    let swatch = |buf: &mut Buffer, y: u16, color: &TextInput| {
        if let Some(color) = parse_hex_color(color.text().trim()) {
            put(buf, area, VALUE_X - 3, y, "  ", Style::default().bg(color));
        }
    };
    let choice = |buf: &mut Buffer, y: u16, text: &str, field: ColorEditField| {
        let style = if focused(field) { FOCUSED } else { VALUE };
        put(buf, area, VALUE_X, y, &format!("< {text} >"), style);
    };

    let kind = if state.is_gradient { "Gradient" } else { "Solid" };
    if state.allows_gradient() {
        label(buf, 0, "Type", ColorEditField::ColorType);
        choice(buf, 0, kind, ColorEditField::ColorType);
    }

    if !state.is_gradient {
        label(buf, 2, "Color", ColorEditField::SolidColor);
        swatch(buf, 2, &state.solid);
        input(buf, 2, &state.solid, ColorEditField::SolidColor, "#rrggbb");
        return;
    }

    label(buf, 1, "From", ColorEditField::GradientFrom);
    swatch(buf, 1, &state.from);
    input(buf, 1, &state.from, ColorEditField::GradientFrom, "#rrggbb");

    label(buf, 2, "To", ColorEditField::GradientTo);
    swatch(buf, 2, &state.to);
    input(buf, 2, &state.to, ColorEditField::GradientTo, "#rrggbb");

    label(buf, 3, "Angle", ColorEditField::GradientAngle);
    input(buf, 3, &state.angle, ColorEditField::GradientAngle, "180 (degrees)");

    label(buf, 4, "Relative", ColorEditField::GradientRelativeTo);
    let relative_to =
        if state.relative_to_workspace { "to the workspace view" } else { "to the window" };
    choice(buf, 4, relative_to, ColorEditField::GradientRelativeTo);

    let from = parse_hex_color(state.from.text().trim());
    let to = parse_hex_color(state.to.text().trim());
    if let (Some(Color::Rgb(r1, g1, b1)), Some(Color::Rgb(r2, g2, b2))) = (from, to) {
        let last = area.width.saturating_sub(1).max(1);
        for x in 0..area.width {
            let mix = |a: u8, b: u8| {
                (u32::from(a) * u32::from(last - x.min(last)) + u32::from(b) * u32::from(x))
                    / u32::from(last)
            };
            let color = Color::Rgb(mix(r1, r2) as u8, mix(g1, g2) as u8, mix(b1, b2) as u8);
            put(buf, area, x, 6, " ", Style::default().bg(color));
        }
    }
}
