use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::{Block, Borders, Widget},
};

use super::draw::{dialog, put, wrap, VALUE};

/// Text shown in place of a tab's usual content
pub struct NoticeWidget<'a> {
    title: Option<&'a str>,
    text: &'a str,
}

impl<'a> NoticeWidget<'a> {
    pub fn plain(text: &'a str) -> Self {
        Self { title: None, text }
    }

    pub fn error(title: &'a str, text: &'a str) -> Self {
        Self { title: Some(title), text }
    }
}

impl Widget for NoticeWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let mut inner = area;
        if let Some(title) = self.title {
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Red))
                .title(title);
            inner = block.inner(area);
            block.render(area, buf);
        }
        for (y, line) in wrap(self.text, inner.width.into()).iter().enumerate() {
            put(buf, inner, 0, y as u16, line, VALUE);
        }
    }
}

/// A box on top of everything else, as large as its text needs
pub struct PopupWidget<'a> {
    title: &'a str,
    text: &'a str,
}

impl<'a> PopupWidget<'a> {
    pub fn new(title: &'a str, text: &'a str) -> Self {
        Self { title, text }
    }
}

impl Widget for PopupWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let width = area.width.min(100);
        let lines = wrap(self.text, width.saturating_sub(4).into());
        let height = (lines.len() + 2).min(area.height.into()) as u16;
        let inner = dialog(buf, area, self.title, (width, height));
        for (y, line) in lines.iter().enumerate() {
            put(buf, inner, 0, y as u16, line, VALUE);
        }
    }
}
