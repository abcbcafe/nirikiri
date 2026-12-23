use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};

use super::draw::{dialog, dialog_footer, put, text_input, DIM, FOCUSED, VALUE};
use crate::model::{ActionType, EditField, EditMode};

/// Widget for editing a keybinding in a modal dialog
pub struct KeybindingEditWidget<'a> {
    edit_mode: &'a EditMode,
    error: Option<&'a str>,
}

impl<'a> KeybindingEditWidget<'a> {
    pub fn new(edit_mode: &'a EditMode, error: Option<&'a str>) -> Self {
        Self { edit_mode, error }
    }
}

impl Widget for KeybindingEditWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let edit = self.edit_mode;
        let title =
            if edit.target.is_none() { " Add Keybinding " } else { " Edit Keybinding " };
        let inner = dialog(buf, area, title, (74, 10));

        const VALUE_X: u16 = 13;
        let input_area = |y: u16| Rect {
            x: inner.x + VALUE_X,
            y: inner.y + y,
            width: inner.width.saturating_sub(VALUE_X),
            height: 1,
        };
        let label = |buf: &mut Buffer, y: u16, text: &str, field: EditField| {
            put(buf, inner, 0, y, text, if edit.focused_field == field { FOCUSED } else { DIM });
        };
        let choice = |buf: &mut Buffer, y: u16, text: &str, field: EditField| {
            let style = if edit.focused_field == field { FOCUSED } else { VALUE };
            put(buf, inner, VALUE_X, y, &format!("< {text} >"), style);
        };

        label(buf, 0, "Key combo", EditField::KeyCombo);
        let focused = edit.focused_field == EditField::KeyCombo;
        text_input(buf, input_area(0), &edit.key_combo, focused, "e.g. Mod+Shift+T");

        label(buf, 1, "Type", EditField::ActionType);
        choice(buf, 1, edit.action_type.label(), EditField::ActionType);

        let (name, example) = match edit.action_type {
            ActionType::Spawn => ("Command", "e.g. firefox --new-window"),
            ActionType::SpawnSh => ("Command", "e.g. notify-send \"$(date)\""),
            ActionType::BuiltIn => ("Action", "e.g. focus-workspace 1"),
        };
        label(buf, 2, name, EditField::ActionValue);
        let focused = edit.focused_field == EditField::ActionValue;
        text_input(buf, input_area(2), &edit.action_value, focused, example);

        label(buf, 3, "Repeat", EditField::Repeat);
        let repeat = match edit.repeat {
            None => "yes (default)",
            Some(true) => "yes",
            Some(false) => "no",
        };
        choice(buf, 3, repeat, EditField::Repeat);

        label(buf, 4, "When locked", EditField::AllowWhenLocked);
        let locked = match edit.allow_when_locked {
            None => "no (default)",
            Some(true) => "yes",
            Some(false) => "no",
        };
        choice(buf, 4, locked, EditField::AllowWhenLocked);

        let hint = "Tab/↑↓: Field  ←→/Space: Change  Enter: OK  Esc: Cancel";
        dialog_footer(buf, inner, self.error, hint);
    }
}
