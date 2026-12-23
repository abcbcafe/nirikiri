/// A single-line text field. The cursor counts characters, not bytes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextInput {
    text: String,
    cursor: usize,
}

impl TextInput {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.chars().count();
        Self { text, cursor }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn byte_at(&self, char_index: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_index)
            .map_or(self.text.len(), |(i, _)| i)
    }

    pub fn insert(&mut self, c: char) {
        let at = self.byte_at(self.cursor);
        self.text.insert(at, c);
        self.cursor += 1;
    }

    /// Insert pasted text. Line breaks become spaces, since the field has one line.
    pub fn paste(&mut self, text: &str) {
        let text = text.trim_end_matches(['\n', '\r']).replace("\r\n", "\n");
        for c in text.chars() {
            match c {
                '\n' | '\r' | '\t' => self.insert(' '),
                c if c.is_control() => {}
                c => self.insert(c),
            }
        }
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.delete();
        }
    }

    /// Delete the character under the cursor.
    pub fn delete(&mut self) {
        let at = self.byte_at(self.cursor);
        if at < self.text.len() {
            self.text.remove(at);
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.text.chars().count());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.text.chars().count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_multi_byte_text() {
        let mut input = TextInput::new("bå");
        input.insert('日');
        input.left();
        input.insert('é');
        assert_eq!(input.text(), "båé日");
        input.backspace();
        input.backspace();
        assert_eq!(input.text(), "b日");
        input.delete();
        input.delete();
        assert_eq!(input.text(), "b");
        input.home();
        input.backspace();
        input.right();
        input.right();
        assert_eq!((input.text(), input.cursor()), ("b", 1));
    }

    #[test]
    fn pasting_never_adds_lines() {
        let mut input = TextInput::default();
        input.paste("one\r\ntwo\tthree\u{7}\n");
        assert_eq!(input.text(), "one two three");
    }
}
