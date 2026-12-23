//! Drawing helpers shared by the widgets. All of them clip, so none can panic on small areas.

use ratatui::{
    buffer::Buffer,
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
    text::Span,
    widgets::{Block, Borders, Clear, Widget},
};

use crate::model::TextInput;

pub const LABEL: Style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
pub const VALUE: Style = Style::new().fg(Color::White);
pub const DIM: Style = Style::new().fg(Color::DarkGray);
pub const FOCUSED: Style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
pub const ERROR: Style = Style::new().fg(Color::Red);

/// Terminal columns a string takes up
pub fn width(text: &str) -> usize {
    Span::raw(text).width()
}

/// Shorten text to a number of columns, ending in "..." if something was cut off
pub fn truncate(text: &str, max: usize) -> String {
    let text = printable(text);
    if width(&text) <= max {
        return text;
    }
    let dots = &"..."[..max.min(3)];
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        if width(&out) + dots.len() > max {
            out.pop();
            break;
        }
    }
    out + dots
}

/// Control characters take no space on screen, so show them as something that does
fn printable(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '·' } else { c }).collect()
}

/// Draw one line of text at an offset inside an area
pub fn put(buf: &mut Buffer, area: Rect, x: u16, y: u16, text: &str, style: Style) {
    let area = area.intersection(buf.area);
    if x < area.width && y < area.height {
        let max = usize::from(area.width - x);
        buf.set_stringn(area.x + x, area.y + y, truncate(text, max), max, style);
    }
}

/// Split text into lines that fit, breaking at spaces and keeping existing line breaks
pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        // Keep indentation: error messages use it to point at things
        let indent = paragraph.len() - paragraph.trim_start().len();
        line.push_str(&paragraph[..indent]);
        for word in paragraph[indent..].split(' ') {
            if !line.trim().is_empty() {
                if width(&line) + 1 + width(word) <= max {
                    line.push(' ');
                } else {
                    lines.push(std::mem::take(&mut line));
                }
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines
}

/// Draw arrows where a list continues beyond what is visible
pub fn scroll_arrows(buf: &mut Buffer, area: Rect, offset: usize, count: usize) {
    let x = area.width.saturating_sub(1);
    if offset > 0 {
        put(buf, area, x, 0, "▲", DIM);
    }
    if offset + usize::from(area.height) < count {
        put(buf, area, x, area.height.saturating_sub(1), "▼", DIM);
    }
}

/// Clear a centered box, draw its border, and return the space inside
pub fn dialog(buf: &mut Buffer, area: Rect, title: &str, size: (u16, u16)) -> Rect {
    let area = area.intersection(buf.area);
    let (width, height) = (size.0.min(area.width), size.1.min(area.height));
    let area = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    Clear.render(area, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(title.to_string());
    let inner = block.inner(area);
    block.render(area, buf);
    inner.inner(Margin::new(1, 0))
}

/// Draw an error if there is one, or else a hint, at the bottom of a dialog
pub fn dialog_footer(buf: &mut Buffer, area: Rect, error: Option<&str>, hint: &str) {
    let (text, style) = match error {
        Some(error) => (error, ERROR),
        None => (hint, DIM),
    };
    let lines = wrap(text, area.width.into());
    let rows = lines.len().min(2) as u16;
    for (i, line) in lines.iter().take(2).enumerate() {
        put(buf, area, 0, (area.height.saturating_sub(rows)) + i as u16, line, style);
    }
}

/// Draw a text field on the first row of an area, scrolled so that the cursor is visible
pub fn text_input(
    buf: &mut Buffer,
    area: Rect,
    input: &TextInput,
    focused: bool,
    placeholder: &str,
) {
    if area.width < 4 || area.height == 0 {
        return;
    }
    let border = if focused { FOCUSED } else { DIM };
    let background =
        Style::default().bg(if focused { Color::DarkGray } else { Color::Black }).fg(Color::White);
    let inner = Rect { x: area.x + 1, width: area.width - 2, height: 1, ..area };
    put(buf, area, 0, 0, "[", border);
    put(buf, area, area.width - 1, 0, "]", border);
    put(buf, inner, 0, 0, &" ".repeat(inner.width.into()), background);

    if input.is_empty() {
        put(buf, inner, 0, 0, placeholder, background.fg(Color::Gray));
    }

    let chars: Vec<String> = printable(input.text()).chars().map(String::from).collect();
    let cursor = input.cursor();
    // Drop characters from the front until the cursor, which needs a column of its own, fits.
    let mut first = 0;
    let mut before: usize = chars[..cursor].iter().map(|c| width(c)).sum();
    while before >= inner.width.into() {
        before -= width(&chars[first]);
        first += 1;
    }

    let mut x = 0;
    for c in &chars[first..] {
        if x + width(c) > inner.width.into() {
            break;
        }
        put(buf, inner, x as u16, 0, c, background);
        x += width(c);
    }
    if focused {
        let under = chars.get(cursor).map_or(" ", |c| c.as_str());
        let style = Style::default().bg(Color::Yellow).fg(Color::Black);
        put(buf, inner, before as u16, 0, under, style);
    }
    if first > 0 {
        put(buf, area, 0, 0, "«", border);
    }
    if first + 1 < chars.len() && chars[first..].iter().map(|c| width(c)).sum::<usize>() > inner.width.into() {
        put(buf, area, area.width - 1, 0, "»", border);
    }
}

/// Parse a hex color as used in the config, ignoring transparency
pub fn parse_hex_color(text: &str) -> Option<Color> {
    let digits: Option<Vec<u8>> =
        text.strip_prefix('#')?.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
    match digits?[..] {
        [r, g, b] | [r, g, b, _] => Some(Color::Rgb(r * 17, g * 17, b * 17)),
        [r1, r2, g1, g2, b1, b2] | [r1, r2, g1, g2, b1, b2, _, _] => {
            Some(Color::Rgb(r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_by_columns() {
        assert_eq!(truncate("hello", 5), "hello");
        assert_eq!(truncate("hello!", 5), "he...");
        assert_eq!(truncate("日本語です", 8), "日本...");
        assert_eq!(truncate("hello", 2), "..");
        assert_eq!(truncate("a\nb", 9), "a·b");
        for max in 0..12 {
            assert!(width(&truncate("å日b本e\u{301}語", max)) <= max);
        }
    }

    #[test]
    fn wrapping_keeps_lines_and_indentation() {
        assert_eq!(wrap("one two three\n\n    | x", 8), ["one two", "three", "", "    | x"]);
    }

    #[test]
    fn hex_colors() {
        assert_eq!(parse_hex_color("#fff"), Some(Color::Rgb(255, 255, 255)));
        assert_eq!(parse_hex_color("#0007"), Some(Color::Rgb(0, 0, 0)));
        assert_eq!(parse_hex_color("#7fc8ff80"), Some(Color::Rgb(0x7f, 0xc8, 0xff)));
        for bad in ["", "#", "red", "#ff", "#åb", "#1234567"] {
            assert_eq!(parse_hex_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_cursor_is_always_visible() {
        for text in ["", "short", "a much longer text than fits", "日本語日本語日本語", "a\nb"] {
            let mut input = TextInput::new(text);
            for _ in 0..=text.chars().count() {
                for width in 0..14 {
                    let area = Rect::new(0, 0, width, 1);
                    let mut buf = Buffer::empty(area);
                    text_input(&mut buf, area, &input, true, "placeholder text");
                    let cursor = buf.content().iter().any(|c| c.bg == Color::Yellow);
                    assert!(cursor || width < 5, "{text:?} at {} in {width}", input.cursor());
                }
                input.left();
            }
        }
    }
}
