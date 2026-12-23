use anyhow::{ensure, Result};
use kdl::{KdlDocument, KdlNode};

use super::document::ConfigDocument;
use super::edit::{self, kdl_string, node_range, NewNode, TextEdits};
use crate::model::{OutputState, Position};

/// The first config section for this output, which is the one niri uses.
fn output_node<'a>(doc: &'a KdlDocument, output: &OutputState) -> Option<&'a KdlNode> {
    doc.nodes().iter().find(|node| {
        node.name().value() == "output"
            && node
                .get(0)
                .and_then(|v| v.as_string())
                .is_some_and(|name| output.matches_config_name(name))
    })
}

fn position_in(doc: &KdlDocument, output: &OutputState) -> Option<Position> {
    let position = edit::find(output_node(doc, output)?.children()?, "position")?;
    let coordinate = |name| position.get(name).and_then(|v| v.as_integer()).map(|n| n as i32);
    Some(Position::new(coordinate("x")?, coordinate("y")?))
}

/// The position this output has in the config, if any.
pub fn configured_position(config: &ConfigDocument, output: &OutputState) -> Option<Position> {
    position_in(config.doc(), output)
}

/// Get the config text with these outputs at these positions.
pub fn edit_output_positions(
    config: &ConfigDocument,
    positions: &[(&OutputState, Position)],
) -> Result<String> {
    let mut text = config.text().to_string();
    for (output, position) in positions {
        let doc = edit::parse(&text)?;
        if position_in(&doc, output) == Some(*position) {
            continue;
        }

        let source = format!("position x={} y={}", position.x, position.y);
        let mut edits = TextEdits::default();
        match output_node(&doc, output) {
            Some(node) => match node.children().and_then(|c| edit::find(c, "position")) {
                Some(old) => edits.replace(node_range(old), source),
                None => edit::insert_child(&mut edits, &text, node, &[NewNode::leaf(source)])?,
            },
            None => {
                let head = format!("output {}", kdl_string(&output.name));
                let node = NewNode::block(head, vec![NewNode::leaf(source)]);
                edit::append_top_level(&mut edits, &text, &node);
            }
        }
        text = edits.apply(&text)?;
    }

    let doc = edit::parse(&text)?;
    for (output, position) in positions {
        ensure!(
            position_in(&doc, output) == Some(*position),
            "internal error: the position of {} would not be saved correctly",
            output.name
        );
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::testing::{assert_niri_accepts, config};

    fn output() -> OutputState {
        OutputState {
            name: "DP-1".into(),
            make: "Acme Inc.".into(),
            model: "Wide 34".into(),
            serial: Some("X1".into()),
            ..OutputState::default()
        }
    }

    fn moved(name: &str, text: &str) -> String {
        let config = config(name, text);
        let out = edit_output_positions(&config, &[(&output(), Position::new(10, -5))]).unwrap();
        assert_niri_accepts(name, &out);
        out
    }

    #[test]
    fn position_edits_touch_nothing_else() {
        assert_eq!(
            moved("pos-replace", "output \"DP-1\" {\n  scale 1.5 // hidpi\n  position x=0 y=0 // here\n}\n"),
            "output \"DP-1\" {\n  scale 1.5 // hidpi\n  position x=10 y=-5 // here\n}\n"
        );
        assert_eq!(
            moved("pos-insert", "output \"DP-1\" {\n  scale 1.5 // hidpi\n}\nprefer-no-csd // x\nbinds {\n}\n"),
            "output \"DP-1\" {\n  scale 1.5 // hidpi\n  position x=10 y=-5\n}\nprefer-no-csd // x\nbinds {\n}\n"
        );
        assert_eq!(
            moved("pos-append", "spawn-at-startup r\"/usr/bin/x\"\n/-output \"DP-1\" {\n}\n"),
            "spawn-at-startup r\"/usr/bin/x\"\n/-output \"DP-1\" {\n}\n\noutput \"DP-1\" {\n    position x=10 y=-5\n}\n"
        );
        assert_eq!(
            moved("pos-bare", "output \"DP-1\"\n"),
            "output \"DP-1\" {\n    position x=10 y=-5\n}\n"
        );
    }

    #[test]
    fn outputs_match_like_niri() {
        for name in ["dp-1", "Acme Inc. Wide 34 X1", "ACME INC. wide 34 x1"] {
            let out = moved("pos-match", &format!("output \"{name}\" {{\n    scale 2\n}}\n"));
            assert_eq!(out, format!("output \"{name}\" {{\n    scale 2\n    position x=10 y=-5\n}}\n"));
        }
        assert!(moved("pos-other", "output \"Acme Inc. Wide 34\" {\n}\n").contains("output \"DP-1\""));
    }
}
