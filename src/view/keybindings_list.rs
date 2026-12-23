use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::{Block, Borders, Widget},
};

use super::draw::{put, scroll_arrows, truncate, width, DIM, FOCUSED, VALUE};
use crate::model::{BindingStatus, KeybindingsViewModel};

/// Widget for displaying the list of keybindings
pub struct KeybindingsListWidget<'a> {
    view_model: &'a KeybindingsViewModel,
    focused: bool,
}

impl<'a> KeybindingsListWidget<'a> {
    pub fn new(view_model: &'a KeybindingsViewModel, focused: bool) -> Self {
        Self { view_model, focused }
    }
}

impl Widget for KeybindingsListWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let vm = self.view_model;
        let filtered = vm.filtered_bindings();

        let mut title = format!(" Keybindings ({}) ", filtered.len());
        if vm.search_mode || !vm.search_query.is_empty() {
            let cursor = if vm.search_mode { "_" } else { "" };
            title.push_str(&format!("[/{}{cursor}] ", vm.search_query));
        }
        let border = if self.focused { Style::default().fg(Color::Cyan) } else { DIM };
        let block = Block::default().borders(Borders::ALL).border_style(border).title(title);
        let inner = block.inner(area);
        block.render(area, buf);

        // Wide enough for the longest combo, within reason
        let longest = filtered.iter().map(|eb| width(&eb.binding.combo)).max().unwrap_or(0);
        let combo_width = longest.min(usize::from(inner.width) / 2);

        let visible =
            filtered.iter().enumerate().skip(vm.scroll_offset).take(inner.height.into());
        for (y, (i, eb)) in visible.enumerate() {
            let y = y as u16;
            let is_selected = i == vm.selected_index;
            let (marker, color) = match eb.status {
                BindingStatus::Modified => ("*", Color::Cyan),
                BindingStatus::Added => ("+", Color::Green),
                BindingStatus::Unchanged => (" ", Color::Gray),
            };
            let style = match (is_selected, self.focused) {
                (true, true) => FOCUSED,
                (true, false) => VALUE,
                (false, _) => Style::default().fg(color),
            };
            let action_style = if !is_selected && eb.status == BindingStatus::Unchanged {
                DIM
            } else {
                style
            };

            let indicator = if is_selected { ">" } else { " " };
            put(buf, inner, 0, y, &format!("{indicator}{marker}"), style);
            put(buf, inner, 2, y, &truncate(&eb.binding.combo, combo_width), style);
            let x = 2 + combo_width as u16 + 2;
            put(buf, inner, x, y, &eb.binding.action.short_description(), action_style);
        }

        scroll_arrows(buf, inner, vm.scroll_offset, filtered.len());
    }
}
