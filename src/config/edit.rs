//! Edits KDL source text in place.
//!
//! The config is never re-serialised from the parsed document: that loses comments, reflows
//! blocks and can change meaning. Instead the parsed document only tells us *where* things are,
//! and everything outside the edited ranges stays byte-for-byte the same.

use anyhow::{bail, Context, Result};
use kdl::{KdlDocument, KdlNode};
use std::ops::Range;

/// niri uses KDL v1 syntax, so always parse as v1.
pub fn parse(text: &str) -> Result<KdlDocument> {
    KdlDocument::parse_v1(text).map_err(|e| {
        let detail = e
            .diagnostics
            .first()
            .map(|d| {
                let line = text
                    .get(..d.span.offset())
                    .map_or(1, |s| s.matches('\n').count() + 1);
                let what = d.message.clone().unwrap_or_else(|| "syntax error".into());
                format!("line {line}: {what}")
            })
            .unwrap_or_else(|| e.to_string());
        anyhow::anyhow!("invalid KDL, {detail}")
    })
}

/// Find a direct child (or top-level node) by name.
pub fn find<'a>(doc: &'a KdlDocument, name: &str) -> Option<&'a KdlNode> {
    doc.nodes().iter().find(|n| n.name().value() == name)
}

/// The bytes a node covers, from its name to its last value or closing brace.
pub fn node_range(node: &KdlNode) -> Range<usize> {
    let span = node.span();
    span.offset()..span.offset() + span.len()
}

/// A set of non-overlapping replacements against one version of the text.
#[derive(Default)]
pub struct TextEdits(Vec<(Range<usize>, String)>);

impl TextEdits {
    pub fn replace(&mut self, range: Range<usize>, text: impl Into<String>) {
        self.0.push((range, text.into()));
    }

    pub fn insert(&mut self, at: usize, text: impl Into<String>) {
        self.replace(at..at, text);
    }

    pub fn delete(&mut self, range: Range<usize>) {
        self.replace(range, "");
    }

    pub fn apply(mut self, text: &str) -> Result<String> {
        self.0.sort_by_key(|(range, _)| (range.start, range.end));
        let mut out = String::with_capacity(text.len() + 256);
        let mut pos = 0;
        for (range, replacement) in &self.0 {
            if range.start < pos {
                bail!("internal error: overlapping config edits");
            }
            out.push_str(text.get(pos..range.start).context("bad edit position")?);
            out.push_str(replacement);
            pos = range.end;
        }
        out.push_str(text.get(pos..).context("bad edit position")?);
        Ok(out)
    }
}

/// A node to be inserted, rendered to fit its surroundings.
pub struct NewNode {
    head: String,
    children: Vec<NewNode>,
}

impl NewNode {
    pub fn leaf(head: impl Into<String>) -> Self {
        Self { head: head.into(), children: Vec::new() }
    }

    pub fn block(head: impl Into<String>, children: Vec<NewNode>) -> Self {
        Self { head: head.into(), children }
    }

    fn render(&self, indent: &str, nl: &str) -> String {
        if self.children.is_empty() {
            return format!("{indent}{}{nl}", self.head);
        }
        let inner = format!("{indent}{INDENT}");
        let children: String = self.children.iter().map(|c| c.render(&inner, nl)).collect();
        format!("{indent}{} {{{nl}{children}{indent}}}{nl}", self.head)
    }

    fn render_inline(&self) -> String {
        if self.children.is_empty() {
            return format!("{};", self.head);
        }
        let children: Vec<_> = self.children.iter().map(NewNode::render_inline).collect();
        format!("{} {{ {} }};", self.head, children.join(" "))
    }
}

const INDENT: &str = "    ";

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// The whitespace a line begins with.
fn line_indent(text: &str, at: usize) -> &str {
    let line = &text[line_start(text, at)..at];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Whether only whitespace precedes `at` on its line.
fn starts_line(text: &str, at: usize) -> bool {
    line_indent(text, at).len() == at - line_start(text, at)
}

/// Add a node at the end of `parent`'s block, creating the block if needed.
pub fn insert_child(
    edits: &mut TextEdits,
    text: &str,
    parent: &KdlNode,
    children: &[NewNode],
) -> Result<()> {
    let range = node_range(parent);
    let nl = newline(text);
    let indent = line_indent(text, range.start);
    let inner = format!("{indent}{INDENT}");
    let render = |indent: &str| -> String {
        children.iter().map(|c| c.render(indent, nl)).collect()
    };

    let Some(block) = parent.children() else {
        edits.insert(range.end, format!(" {{{nl}{}{indent}}}", render(&inner)));
        return Ok(());
    };

    let close = range.end - 1;
    if text.as_bytes().get(close) != Some(&b'}') {
        bail!("could not find the end of the `{}` block", parent.name().value());
    }

    let close_line = line_start(text, close);
    if close_line > range.start && starts_line(text, close) {
        // The closing brace is on its own line: add lines above it, indented like its siblings.
        let sibling = block
            .nodes()
            .iter()
            .map(|n| node_range(n).start)
            .find(|&start| starts_line(text, start));
        let inner = sibling.map_or(inner.as_str(), |start| line_indent(text, start));
        edits.insert(close_line, render(inner));
    } else {
        // Inline block such as `{ a; b; }`.
        let end = text[..close].trim_end().len();
        let sep = if text[..end].ends_with(['{', ';']) { " " } else { "; " };
        let pad = if end == close { " " } else { "" };
        let inline: Vec<_> = children.iter().map(NewNode::render_inline).collect();
        edits.insert(end, format!("{sep}{}{pad}", inline.join(" ")));
    }
    Ok(())
}

/// Add a node at the end of the file.
pub fn append_top_level(edits: &mut TextEdits, text: &str, node: &NewNode) {
    let nl = newline(text);
    let gap = if text.trim().is_empty() {
        String::new()
    } else if text.ends_with('\n') {
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    edits.insert(text.len(), format!("{gap}{}", node.render("", nl)));
}

/// Remove a node together with its terminator, and its whole line if nothing else is on it.
/// A `//` comment trailing the node describes that node, so it goes too.
pub fn remove_node(edits: &mut TextEdits, text: &str, node: &KdlNode) {
    let range = node_range(node);
    let skip_blanks = |at: usize| {
        let rest = &text[at..];
        at + (rest.len() - rest.trim_start_matches([' ', '\t']).len())
    };

    let mut end = range.end;
    let after = skip_blanks(end);
    if text[after..].starts_with(';') {
        end = after + 1;
    }
    let after = skip_blanks(end);
    let line_end = text[after..].find('\n').map_or(text.len(), |i| after + i);
    let tail = text[after..line_end].trim();
    let ends_line = tail.is_empty() || tail.starts_with("//");

    if ends_line && starts_line(text, range.start) {
        let next = (line_end + 1).min(text.len());
        edits.delete(line_start(text, range.start)..next);
    } else if ends_line || tail.starts_with('}') {
        edits.delete(range.start..end);
    } else {
        edits.delete(range.start..after);
    }
}

/// Quote a string as KDL v1.
pub fn kdl_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Write a node or property name, quoted only when KDL v1 requires it.
pub fn kdl_ident(s: &str) -> String {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let mut chars = s.chars();
    let first = chars.next();
    let numeric = digit(first) || (matches!(first, Some('+' | '-')) && digit(chars.next()));
    let bare = !s.is_empty()
        && !numeric
        && !matches!(s, "true" | "false" | "null")
        && s.chars().all(|c| {
            !c.is_whitespace() && !c.is_control() && !"\\/(){}<>;[]=,\"".contains(c)
        });
    if bare {
        s.to_string()
    } else {
        kdl_string(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(text: &str, parent: &str, child: &str) -> String {
        let doc = parse(text).unwrap();
        let mut edits = TextEdits::default();
        let node = find(&doc, parent).unwrap();
        insert_child(&mut edits, text, node, &[NewNode::leaf(child)]).unwrap();
        let out = edits.apply(text).unwrap();
        let doc = parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}"));
        let names: Vec<_> = find(&doc, parent).unwrap().children().unwrap().nodes().to_vec();
        assert_eq!(names.last().unwrap().name().value(), child, "{out}");
        out
    }

    fn remove(text: &str, parent: &str, child: &str) -> String {
        let doc = parse(text).unwrap();
        let mut edits = TextEdits::default();
        let block = find(&doc, parent).unwrap().children().unwrap();
        remove_node(&mut edits, text, find(block, child).unwrap());
        let out = edits.apply(text).unwrap();
        parse(&out).unwrap_or_else(|e| panic!("{e}\n{out}"));
        out
    }

    #[test]
    fn inserts_match_the_surrounding_style() {
        assert_eq!(insert("a {\n  b 1 // x\n}\n", "a", "c"), "a {\n  b 1 // x\n  c\n}\n");
        assert_eq!(insert("a {\n}\n", "a", "c"), "a {\n    c\n}\n");
        assert_eq!(insert("a {\n\t// only a comment {\n}", "a", "c"), "a {\n\t// only a comment {\n    c\n}");
        assert_eq!(insert("a { b; }\n", "a", "c"), "a { b; c; }\n");
        assert_eq!(insert("a { b { x; }; }\n", "a", "c"), "a { b { x; }; c; }\n");
        assert_eq!(insert("a {}\n", "a", "c"), "a { c; }\n");
        assert_eq!(insert("a { }\n", "a", "c"), "a { c; }\n");
        assert_eq!(insert("a\nz\n", "a", "c"), "a {\n    c\n}\nz\n");
        assert_eq!(insert("a {\r\n  b\r\n}\r\n", "a", "c"), "a {\r\n  b\r\n  c\r\n}\r\n");
        assert_eq!(insert("// å\na {\n  b \"å\"\n}\n", "a", "c"), "// å\na {\n  b \"å\"\n  c\n}\n");
    }

    #[test]
    fn removes_only_the_node() {
        assert_eq!(remove("a {\n  // keep\n  b 1 // gone\n  c\n}\n", "a", "b"), "a {\n  // keep\n  c\n}\n");
        assert_eq!(remove("a { b; c; }\n", "a", "b"), "a { c; }\n");
        assert_eq!(remove("a { b; c; }\n", "a", "c"), "a { b;  }\n");
        assert_eq!(remove("a { b; }", "a", "b"), "a {  }");
        assert_eq!(remove("a {\n  b {\n    x\n  }\n  c\n}\n", "a", "b"), "a {\n  c\n}\n");
        assert_eq!(remove("a {\n  b; c\n}\n", "a", "b"), "a {\n  c\n}\n");
        assert_eq!(remove("a {\n  c; b // note\n}\n", "a", "b"), "a {\n  c;  // note\n}\n");
    }

    #[test]
    fn strings_and_names_round_trip() {
        for s in ["", "a", "1", "-1", "+", "-", "true", "a b", "\"\\/\n\t", "å", "\u{7}", "a=b", "Mod+T"] {
            let text = format!("{} {}\n", kdl_ident(s), kdl_string(s));
            let doc = parse(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
            assert_eq!(doc.nodes()[0].name().value(), s, "{text}");
            assert_eq!(doc.nodes()[0].get(0).unwrap().as_string(), Some(s), "{text}");
        }
        assert_eq!(kdl_ident("Mod+T"), "Mod+T");
    }

    #[test]
    fn overlapping_edits_are_refused() {
        let mut edits = TextEdits::default();
        edits.delete(0..3);
        edits.delete(2..4);
        assert!(edits.apply("abcdef").is_err());
    }
}
