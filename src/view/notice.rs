use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::{Block, Borders, Widget},
};

use super::draw::{dialog, put, scroll_arrows, wrap, VALUE};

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
    scroll: usize,
}

impl<'a> PopupWidget<'a> {
    pub fn new(title: &'a str, text: &'a str) -> Self {
        Self { title, text, scroll: 0 }
    }

    pub fn scrolled(self, scroll: usize) -> Self {
        Self { scroll, ..self }
    }

    fn width(area: Rect) -> u16 {
        area.width.min(100)
    }

    fn lines(&self, area: Rect) -> Vec<String> {
        wrap(self.text, Self::width(area).saturating_sub(4).into())
    }

    /// How far the text can be scrolled when drawn in this area
    pub fn max_scroll(&self, area: Rect) -> usize {
        (self.lines(area).len() + 2).saturating_sub(area.height.into())
    }
}

impl Widget for PopupWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let lines = self.lines(area);
        let height = (lines.len() + 2).min(area.height.into()) as u16;
        let inner = dialog(buf, area, self.title, (Self::width(area), height));
        for (y, line) in lines.iter().skip(self.scroll).enumerate() {
            put(buf, inner, 0, y as u16, line, VALUE);
        }
        // In the margin, so that the arrows cover no text
        let margin = Rect { width: inner.width + 1, ..inner };
        scroll_arrows(buf, margin, self.scroll, lines.len());
    }
}
