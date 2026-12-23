use ratatui::{
    buffer::Buffer,
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Widget},
};

use super::draw::{put, wrap, DIM, LABEL, VALUE};
use crate::model::{BindingStatus, EffectiveBinding};

/// Widget for displaying details of a selected keybinding
pub struct KeybindingDetailWidget {
    binding: Option<EffectiveBinding>,
}

impl KeybindingDetailWidget {
    pub fn new(binding: Option<EffectiveBinding>) -> Self {
        Self { binding }
    }
}

impl Widget for KeybindingDetailWidget {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let block =
            Block::default().borders(Borders::ALL).border_style(DIM).title(" Details ");
        let inner = block.inner(area).inner(Margin::new(1, 0));
        block.render(area, buf);

        let Some(EffectiveBinding { binding, status, .. }) = self.binding else {
            put(buf, inner, 0, 0, "No binding selected", DIM);
            return;
        };

        put(buf, inner, 0, 0, "Key Combo:", LABEL);
        put(buf, inner, 11, 0, &binding.combo, VALUE);

        put(buf, inner, 0, 1, "Action:", LABEL);
        let mut y = 1;
        // Show the whole action: it is cut short in the list
        for line in wrap(&binding.action.to_string(), inner.width.saturating_sub(8).into()) {
            put(buf, inner, 8, y, &line, VALUE);
            y += 1;
        }

        y += 1;
        put(buf, inner, 0, y, "Properties:", LABEL);
        let properties = [
            ("repeat", binding.properties.repeat.map(|b| b.to_string()), "true"),
            ("cooldown-ms", binding.properties.cooldown_ms.map(|n| n.to_string()), "none"),
            (
                "allow-when-locked",
                binding.properties.allow_when_locked.map(|b| b.to_string()),
                "false",
            ),
        ];
        for (name, value, default) in properties {
            y += 1;
            put(buf, inner, 2, y, &format!("{name}:"), DIM);
            match value {
                Some(value) => put(buf, inner, 21, y, &value, VALUE),
                None => put(buf, inner, 21, y, &format!("{default} (default)"), DIM),
            }
        }

        y += 2;
        put(buf, inner, 0, y, "Category:", LABEL);
        put(buf, inner, 10, y, binding.action.category(), VALUE);

        let (label, color) = match status {
            BindingStatus::Modified => ("* Modified (unsaved)", Color::Cyan),
            BindingStatus::Added => ("+ New (unsaved)", Color::Green),
            BindingStatus::Unchanged => return,
        };
        let style = Style::default().fg(color).add_modifier(Modifier::ITALIC);
        put(buf, inner, 0, y + 2, label, style);
    }
}
