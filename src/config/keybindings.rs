use anyhow::{ensure, Result};
use kdl::{KdlNode, KdlValue};

use super::document::ConfigDocument;
use super::edit::{self, kdl_ident, kdl_string, node_range, NewNode, TextEdits};
use crate::model::{
    ActionArg, ActionValue, BindingAction, BindingProperties, Keybinding, KeybindingChanges,
};

fn bind_nodes(config: &ConfigDocument) -> &[KdlNode] {
    edit::find(config.doc(), "binds")
        .and_then(|binds| binds.children())
        .map_or(&[], |children| children.nodes())
}

/// Read the binds section. The result has exactly one entry per node in it, so positions in the
/// list identify nodes in the config.
pub fn parse_keybindings(config: &ConfigDocument) -> Vec<Keybinding> {
    bind_nodes(config).iter().map(parse_binding).collect()
}

fn parse_binding(node: &KdlNode) -> Keybinding {
    Keybinding {
        combo: node.name().value().to_string(),
        properties: BindingProperties {
            repeat: node.get("repeat").and_then(|v| v.as_bool()),
            cooldown_ms: node.get("cooldown-ms").and_then(|v| v.as_integer()),
            allow_when_locked: node.get("allow-when-locked").and_then(|v| v.as_bool()),
        },
        action: action_node(node).map_or_else(
            || BindingAction::BuiltIn { name: String::new(), args: Vec::new() },
            parse_action,
        ),
    }
}

fn action_node(node: &KdlNode) -> Option<&KdlNode> {
    node.children()?.nodes().first()
}

fn parse_action(node: &KdlNode) -> BindingAction {
    let name = node.name().value();
    let strings: Option<Vec<String>> = node
        .entries()
        .iter()
        .map(|e| match e.name() {
            None => e.value().as_string().map(str::to_string),
            Some(_) => None,
        })
        .collect();

    match (name, strings) {
        ("spawn", Some(args)) => BindingAction::Spawn(args),
        ("spawn-sh", Some(args)) if args.len() == 1 => BindingAction::SpawnSh(args[0].clone()),
        _ => BindingAction::BuiltIn {
            name: name.to_string(),
            args: node
                .entries()
                .iter()
                .map(|e| ActionArg {
                    name: e.name().map(|n| n.value().to_string()),
                    value: match e.value() {
                        KdlValue::String(s) => ActionValue::String(s.clone()),
                        KdlValue::Integer(n) => ActionValue::Int(*n),
                        KdlValue::Float(n) => ActionValue::Float(*n),
                        KdlValue::Bool(b) => ActionValue::Bool(*b),
                        KdlValue::Null => ActionValue::Null,
                    },
                })
                .collect(),
        },
    }
}

fn action_source(action: &BindingAction) -> String {
    let (name, args): (&str, Vec<String>) = match action {
        BindingAction::Spawn(args) => ("spawn", args.iter().map(|a| kdl_string(a)).collect()),
        BindingAction::SpawnSh(cmd) => ("spawn-sh", vec![kdl_string(cmd)]),
        BindingAction::BuiltIn { name, args } => (name, args.iter().map(arg_source).collect()),
    };
    let mut source = kdl_ident(name);
    for arg in args {
        source.push(' ');
        source.push_str(&arg);
    }
    source
}

fn arg_source(arg: &ActionArg) -> String {
    let value = match &arg.value {
        ActionValue::String(s) => kdl_string(s),
        ActionValue::Int(n) => n.to_string(),
        ActionValue::Float(n) => format!("{n:?}"),
        ActionValue::Bool(b) => b.to_string(),
        ActionValue::Null => "null".to_string(),
    };
    match &arg.name {
        Some(name) => format!("{}={value}", kdl_ident(name)),
        None => value,
    }
}

fn binding_source(binding: &Keybinding) -> String {
    let mut source = kdl_ident(&binding.combo);
    if let Some(repeat) = binding.properties.repeat {
        source.push_str(&format!(" repeat={repeat}"));
    }
    if let Some(ms) = binding.properties.cooldown_ms {
        source.push_str(&format!(" cooldown-ms={ms}"));
    }
    if let Some(allow) = binding.properties.allow_when_locked {
        source.push_str(&format!(" allow-when-locked={allow}"));
    }
    format!("{source} {{ {}; }}", action_source(&binding.action))
}

/// Get the config text with the changes applied.
pub fn edit_keybindings(config: &ConfigDocument, changes: &KeybindingChanges) -> Result<String> {
    let text = config.text();
    let nodes = bind_nodes(config);
    let old = parse_keybindings(config);
    let mut edits = TextEdits::default();
    let mut expected = Vec::new();

    for (i, (node, old)) in nodes.iter().zip(&old).enumerate() {
        if changes.deleted.contains(&i) {
            edit::remove_node(&mut edits, text, node)?;
        } else if let Some(new) = changes.modified.get(&i) {
            edit_binding(&mut edits, text, node, old, new)?;
            expected.push(new.clone());
        } else {
            expected.push(old.clone());
        }
    }

    // Inserting next to a deleted last bind would overlap, so add in a second step.
    let mut text = edits.apply(text)?;
    if !changes.added.is_empty() {
        let doc = edit::parse(&text)?;
        let new = changes.added.iter().map(|b| NewNode::leaf(binding_source(b))).collect::<Vec<_>>();
        let mut edits = TextEdits::default();
        match edit::find(&doc, "binds") {
            Some(binds) => {
                // Binds always end in a block, so they need no terminator of their own.
                edit::insert_child(&mut edits, &text, binds, &new)?;
            }
            None => edit::append_top_level(&mut edits, &text, &NewNode::block("binds", new)),
        }
        text = edits.apply(&text)?;
        expected.extend(changes.added.iter().cloned());
    }

    let doc = edit::parse(&text)?;
    let result: Vec<_> = edit::find(&doc, "binds")
        .and_then(|b| b.children())
        .map_or(&[][..], |c| c.nodes())
        .iter()
        .map(parse_binding)
        .collect();
    ensure!(result == expected, "internal error: the keybindings would not be saved correctly");
    Ok(text)
}

/// Change only the parts of a bind that differ, leaving everything else about it alone.
fn edit_binding(
    edits: &mut TextEdits,
    text: &str,
    node: &KdlNode,
    old: &Keybinding,
    new: &Keybinding,
) -> Result<()> {
    let span = node.name().span();
    let name = span.offset()..span.offset() + span.len();
    if old.combo != new.combo {
        edits.replace(name.clone(), kdl_ident(&new.combo));
    }

    let mut inserted = String::new();
    let mut property = |key: &str, old: Option<bool>, new: Option<bool>| {
        if old == new {
            return;
        }
        let mut entries =
            node.entries().iter().filter(|e| e.name().is_some_and(|n| n.value() == key)).peekable();
        if entries.peek().is_none() {
            inserted.extend(new.map(|value| format!(" {key}={value}")));
        }
        for entry in entries {
            let range = entry.span().offset()..entry.span().offset() + entry.span().len();
            match new {
                Some(value) => edits.replace(range, format!("{key}={value}")),
                None => {
                    let before = &text[..range.start];
                    let start = before.trim_end_matches([' ', '\t']).len();
                    edits.delete(start..range.end);
                }
            }
        }
    };
    property("repeat", old.properties.repeat, new.properties.repeat);
    property("allow-when-locked", old.properties.allow_when_locked, new.properties.allow_when_locked);
    if !inserted.is_empty() {
        edits.insert(name.end, inserted);
    }

    if old.action != new.action {
        let source = action_source(&new.action);
        match action_node(node) {
            Some(action) => edits.replace(node_range(action), source),
            None => edit::insert_child(edits, text, node, &[NewNode::leaf(source)])?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::testing::{assert_niri_accepts, config};
    use crate::model::{BindingSource, EditMode, TextInput};

    const BINDS: &str = r##"prefer-no-csd // no title bars
binds {
    // Terminal, the most used one
    Mod+T hotkey-overlay-title="Term" cooldown-ms=150 allow-inhibiting=false { spawn "sh" "-c" "notify-send hello world"; } // trailing
    ISO_Level3_Shift+Q { close-window; }
    Super+Alt+S allow-when-locked=true hotkey-overlay-title=null { spawn-sh "pkill orca || exec orca"; }
    /-Mod+X { quit; }
    Mod+E { quit skip-confirmation=true; }
    Mod+1 { focus-workspace "2"; }

    Mod+W {
        set-column-width "100" // wide
    }
    Mod+A { spawn; }
}
spawn-at-startup r"/usr/bin/waybar"
"##;

    fn edited(name: &str, change: impl FnOnce(&[Keybinding], &mut KeybindingChanges)) -> String {
        let config = config(name, BINDS);
        let mut changes = KeybindingChanges::default();
        change(&parse_keybindings(&config), &mut changes);
        let out = edit_keybindings(&config, &changes).unwrap();
        assert_niri_accepts(name, &out);
        out
    }

    #[test]
    fn opening_and_confirming_changes_nothing() {
        for binding in parse_keybindings(&config("binds-open", BINDS)) {
            let edit = EditMode::from_binding(BindingSource::Config(0), &binding);
            assert_eq!(edit.to_keybinding(), Ok(binding));
        }
        assert_eq!(edited("binds-noop", |_, _| ()), BINDS);
    }

    #[test]
    fn each_edit_changes_only_its_own_text() {
        let out = edited("binds-repeat", |old, changes| {
            let mut new = old[0].clone();
            new.properties.repeat = Some(false);
            changes.modified.insert(0, new);
        });
        assert_eq!(out, BINDS.replace("Mod+T hotkey", "Mod+T repeat=false hotkey"));

        let out = edited("binds-combo", |old, changes| {
            changes.modified.insert(1, Keybinding { combo: "Mod5+W".into(), ..old[1].clone() });
        });
        assert_eq!(out, BINDS.replace("ISO_Level3_Shift+Q", "Mod5+W"));

        let out = edited("binds-prop", |old, changes| {
            let mut new = old[2].clone();
            new.properties.allow_when_locked = None;
            changes.modified.insert(2, new);
        });
        assert_eq!(out, BINDS.replace(" allow-when-locked=true", ""));

        let out = edited("binds-action", |old, changes| {
            let mut edit = EditMode::from_binding(BindingSource::Config(5), &old[5]);
            edit.action_value = TextInput::new("set-column-width 50%");
            changes.modified.insert(5, edit.to_keybinding().unwrap());
        });
        assert_eq!(out, BINDS.replace("\"100\"", "\"50%\""));
    }

    #[test]
    fn mixed_changes_hit_the_right_binds() {
        let out = edited("binds-mixed", |old, changes| {
            changes.deleted.extend([0, 6]);
            changes.modified.insert(1, Keybinding { combo: "Mod+Q".into(), ..old[1].clone() });
            // Editing and then deleting a bind deletes it
            changes.modified.insert(4, Keybinding { combo: "Mod+9".into(), ..old[4].clone() });
            changes.deleted.insert(4);
            changes.added.push(Keybinding { combo: "Mod+T".into(), ..old[0].clone() });
        });
        assert_eq!(
            out,
            r##"prefer-no-csd // no title bars
binds {
    // Terminal, the most used one
    Mod+Q { close-window; }
    Super+Alt+S allow-when-locked=true hotkey-overlay-title=null { spawn-sh "pkill orca || exec orca"; }
    /-Mod+X { quit; }
    Mod+E { quit skip-confirmation=true; }

    Mod+W {
        set-column-width "100" // wide
    }
    Mod+T cooldown-ms=150 { spawn "sh" "-c" "notify-send hello world"; }
}
spawn-at-startup r"/usr/bin/waybar"
"##
        );
    }

    #[test]
    fn binds_can_be_added_anywhere() {
        let new = Keybinding {
            combo: "1".into(),
            properties: BindingProperties { repeat: Some(false), ..Default::default() },
            action: BindingAction::Spawn(vec!["a\"b\\c".into(), "/x y".into()]),
        };
        let changes = KeybindingChanges { added: vec![new], ..Default::default() };
        let bind = r#""1" repeat=false { spawn "a\"b\\c" "/x y"; }"#;
        for (before, after) in [
            ("", format!("binds {{\n    {bind}\n}}\n")),
            ("prefer-no-csd", format!("prefer-no-csd\n\nbinds {{\n    {bind}\n}}\n")),
            ("binds {}\n", format!("binds {{ {bind}; }}\n")),
            ("binds { Mod+A { quit; }; }\n", format!("binds {{ Mod+A {{ quit; }}; {bind}; }}\n")),
            ("binds {\n}\n", format!("binds {{\n    {bind}\n}}\n")),
        ] {
            let out = edit_keybindings(&config("binds-add", before), &changes).unwrap();
            assert_eq!(out, after);
            assert_niri_accepts("binds-add", &out);
        }
    }
}
