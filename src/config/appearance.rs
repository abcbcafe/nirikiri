use anyhow::{bail, ensure, Result};
use kdl::{KdlDocument, KdlNode, KdlValue};

use super::document::ConfigDocument;
use super::edit::{self, kdl_string, node_range, NewNode, TextEdits};
use crate::model::{
    AppearanceField, AppearanceSection, AppearanceSettings, CenterFocusedColumn, ColorValue,
    FieldValue,
};

/// Read appearance settings from the layout block. Fields the config does not set are left out.
pub fn parse_appearance(config: &ConfigDocument) -> AppearanceSettings {
    let fields = AppearanceSection::all().iter().flat_map(|s| s.fields());
    AppearanceSettings::new(fields.filter_map(|&f| Some((f, read_field(config.doc(), f)?))))
}

/// The config node holding a section's settings.
fn section_name(section: AppearanceSection) -> Option<&'static str> {
    match section {
        AppearanceSection::General => None,
        AppearanceSection::FocusRing => Some("focus-ring"),
        AppearanceSection::Border => Some("border"),
        AppearanceSection::Shadow => Some("shadow"),
        AppearanceSection::Struts => Some("struts"),
    }
}

/// Settings directly in `layout`, or in one of its sections.
fn settings_block<'a>(doc: &'a KdlDocument, section: Option<&str>) -> Option<&'a KdlDocument> {
    let layout = edit::find(doc, "layout")?.children()?;
    match section {
        Some(name) => edit::find(layout, name)?.children(),
        None => Some(layout),
    }
}

fn read_field(doc: &KdlDocument, field: AppearanceField) -> Option<FieldValue> {
    use AppearanceField::*;
    let section = section_name(field.section());

    // An empty border section means "on", unlike a missing one.
    if field == BorderEnabled {
        let layout = edit::find(doc, "layout")?.children()?;
        let has = |name| {
            settings_block(doc, section).is_some_and(|block| edit::find(block, name).is_some())
        };
        edit::find(layout, "border")?;
        return Some(FieldValue::Boolean(has("on") || !has("off")));
    }

    let block = settings_block(doc, section)?;
    let node = || edit::find(block, field.name());
    let has = |name| edit::find(block, name).is_some();
    let number = |value: &KdlValue| match value {
        KdlValue::Integer(n) => Some(*n as f64),
        KdlValue::Float(n) => Some(*n),
        _ => None,
    };

    match field {
        // With both flags present, niri lets `on` win here but `off` win for shadows.
        FocusRingEnabled if has("on") => Some(FieldValue::Boolean(true)),
        FocusRingEnabled => has("off").then_some(FieldValue::Boolean(false)),
        ShadowEnabled if has("off") => Some(FieldValue::Boolean(false)),
        ShadowEnabled => has("on").then_some(FieldValue::Boolean(true)),
        ShadowDrawBehindWindow => node()?.get(0)?.as_bool().map(FieldValue::Boolean),
        ShadowOffsetX | ShadowOffsetY => {
            let axis = if field == ShadowOffsetX { "x" } else { "y" };
            // A coordinate left out of an existing offset is 0.
            let value = edit::find(block, "offset")?.get(axis);
            Some(FieldValue::Number(value.and_then(number).unwrap_or(0.0)))
        }
        CenterFocusedColumn => {
            let value = node()?.get(0)?.as_string()?;
            self::CenterFocusedColumn::from_str(value).map(FieldValue::Enum)
        }
        StrutsLeft | StrutsRight | StrutsTop | StrutsBottom => {
            Some(FieldValue::OptionalNumber(Some(number(node()?.get(0)?)?)))
        }
        _ if field.is_color() => {
            // The gradient wins when both are set.
            let gradient = gradient_name(field)
                .and_then(|name| edit::find(block, &name))
                .and_then(parse_gradient);
            gradient.or_else(|| node().and_then(parse_color)).map(FieldValue::Color)
        }
        _ => number(node()?.get(0)?).map(FieldValue::Number),
    }
}

/// The node that holds a gradient for a colour field, e.g. `active-gradient`.
fn gradient_name(field: AppearanceField) -> Option<String> {
    field
        .supports_gradient()
        .then(|| field.name().replace("-color", "-gradient"))
}

fn parse_color(node: &KdlNode) -> Option<ColorValue> {
    if let Some(color) = node.get(0)?.as_string() {
        return Some(ColorValue::Solid(color.to_string()));
    }
    // niri also accepts four numbers: red, green, blue, alpha.
    let channels: Option<Vec<u8>> =
        (0..4).map(|i| node.get(i)?.as_integer()?.try_into().ok()).collect();
    let hex: String = channels?.iter().map(|c| format!("{c:02x}")).collect();
    Some(ColorValue::Solid(format!("#{hex}")))
}

fn parse_gradient(node: &KdlNode) -> Option<ColorValue> {
    let string = |name| node.get(name).and_then(|v| v.as_string()).map(str::to_string);
    Some(ColorValue::Gradient {
        from: string("from")?,
        to: string("to")?,
        angle: node.get("angle").and_then(|v| v.as_integer()).map(|v| v as i32),
        // "window" is the default, so treat it the same as leaving it out.
        relative_to: string("relative-to").filter(|r| r != "window"),
        color_space: string("in"),
    })
}

/// Get the config text with these fields set. Only the nodes for these fields change.
pub fn edit_appearance(
    config: &ConfigDocument,
    changes: &[(AppearanceField, FieldValue)],
) -> Result<String> {
    let border = AppearanceField::BorderEnabled;
    let changes_border = |(f, _): &(AppearanceField, _)| f.section() == AppearanceSection::Border;
    if config.has_includes()
        && read_field(config.doc(), border).is_none()
        && changes.iter().any(changes_border)
        && !changes.iter().any(|(f, _)| *f == border)
    {
        // A new border section has to say on or off, which would override an included file.
        bail!("an included file may control the border; set `enabled` for it here first");
    }

    let mut text = config.text().to_string();
    for (field, value) in changes {
        text = write_field(&text, *field, value)?;
    }

    // Every field must now read as asked for, and the others as before.
    let doc = edit::parse(&text)?;
    let value_in = |doc, field: AppearanceField| {
        read_field(doc, field).unwrap_or_else(|| field.default_value())
    };
    for field in AppearanceSection::all().iter().flat_map(|s| s.fields()) {
        let expected = match changes.iter().find(|(f, _)| f == field) {
            Some((_, value)) => value.clone(),
            None => value_in(config.doc(), *field),
        };
        ensure!(
            value_in(&doc, *field) == expected,
            "internal error: {} {} would not be saved correctly",
            field.section().name(),
            field.name()
        );
    }
    Ok(text)
}

fn write_field(text: &str, field: AppearanceField, value: &FieldValue) -> Result<String> {
    use AppearanceField::*;
    let section = section_name(field.section());
    let name = field.name();

    match (field, value) {
        // The focus ring is on by default, so turning it on only needs `off` gone.
        (FocusRingEnabled, FieldValue::Boolean(true)) => remove(text, section, "off"),
        (FocusRingEnabled | BorderEnabled, FieldValue::Boolean(false)) => {
            set(&remove(text, section, "on")?, section, "off", "off")
        }
        (BorderEnabled | ShadowEnabled, FieldValue::Boolean(true)) => {
            set(&remove(text, section, "off")?, section, "on", "on")
        }
        // Shadows are off by default.
        (ShadowEnabled, FieldValue::Boolean(false)) => remove(text, section, "on"),
        (ShadowOffsetX | ShadowOffsetY, FieldValue::Number(new)) => {
            let doc = edit::parse(text)?;
            let axis = |f: AppearanceField| {
                if f == field {
                    return number_source(*new);
                }
                read_field(&doc, f).unwrap_or_else(|| f.default_value()).to_string()
            };
            let source = format!("offset x={} y={}", axis(ShadowOffsetX), axis(ShadowOffsetY));
            set(text, section, "offset", &source)
        }
        (_, FieldValue::Color(color)) => write_color(text, section, field, color),
        (_, FieldValue::OptionalNumber(None)) => remove(text, section, name),
        (_, FieldValue::Number(n) | FieldValue::OptionalNumber(Some(n))) => {
            set(text, section, name, &format!("{name} {}", number_source(*n)))
        }
        (_, FieldValue::Boolean(b)) => set(text, section, name, &format!("{name} {b}")),
        (_, FieldValue::Enum(e)) => {
            set(text, section, name, &format!("{name} {}", kdl_string(e.as_str())))
        }
    }
}

fn write_color(
    text: &str,
    section: Option<&str>,
    field: AppearanceField,
    color: &ColorValue,
) -> Result<String> {
    let name = field.name();
    let gradient_name = gradient_name(field);
    match color {
        ColorValue::Solid(c) => {
            let source = format!("{name} {}", kdl_string(c));
            let text = set(text, section, name, &source)?;
            match gradient_name {
                Some(gradient) => remove(&text, section, &gradient),
                None => Ok(text),
            }
        }
        ColorValue::Gradient { from, to, angle, relative_to, color_space } => {
            let Some(name) = gradient_name else {
                bail!("niri does not support a gradient for {name}");
            };
            // Any solid colour stays as it is: niri prefers the gradient.
            let mut source = format!("{name} from={} to={}", kdl_string(from), kdl_string(to));
            if let Some(angle) = angle {
                source.push_str(&format!(" angle={angle}"));
            }
            if let Some(relative_to) = relative_to {
                source.push_str(&format!(" relative-to={}", kdl_string(relative_to)));
            }
            if let Some(color_space) = color_space {
                source.push_str(&format!(" in={}", kdl_string(color_space)));
            }
            set(text, section, &name, &source)
        }
    }
}

/// `f64`'s own formatting already leaves out a needless `.0`.
fn number_source(n: f64) -> String {
    n.to_string()
}

/// Replace a node in a settings block, or add it and whatever blocks it needs.
fn set(text: &str, section: Option<&str>, name: &str, source: &str) -> Result<String> {
    let doc = edit::parse(text)?;
    let mut edits = TextEdits::default();
    let new = || NewNode::leaf(source);

    if let Some(old) = settings_block(&doc, section).and_then(|block| edit::find(block, name)) {
        edits.replace(node_range(old), source);
        return edits.apply(text);
    }

    // Merely adding a border section would switch borders on, so say `off` unless asked to.
    let new_section = |section: &str| {
        let mut children = vec![new()];
        if section == "border" && !matches!(name, "on" | "off") {
            children.insert(0, NewNode::leaf("off"));
        }
        NewNode::block(section, children)
    };

    let layout = edit::find(&doc, "layout");
    let existing = section
        .and_then(|name| edit::find(layout.and_then(|l| l.children())?, name));
    match (layout, section, existing) {
        (_, Some(_), Some(node)) => edit::insert_child(&mut edits, text, node, &[new()])?,
        (Some(layout), Some(section), None) => {
            edit::insert_child(&mut edits, text, layout, &[new_section(section)])?;
        }
        (Some(layout), None, _) => edit::insert_child(&mut edits, text, layout, &[new()])?,
        (None, section, _) => {
            let child = section.map_or_else(new, new_section);
            edit::append_top_level(&mut edits, text, &NewNode::block("layout", vec![child]));
        }
    }
    edits.apply(text)
}

/// Remove a node from a settings block, if it is there.
fn remove(text: &str, section: Option<&str>, name: &str) -> Result<String> {
    let doc = edit::parse(text)?;
    let mut edits = TextEdits::default();
    if let Some(node) = settings_block(&doc, section).and_then(|block| edit::find(block, name)) {
        edit::remove_node(&mut edits, text, node)?;
    }
    edits.apply(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::testing::{assert_niri_accepts, config};
    use AppearanceField::*;

    fn solid(color: &str) -> FieldValue {
        FieldValue::Color(ColorValue::Solid(color.into()))
    }

    fn gradient(from: &str, to: &str) -> FieldValue {
        FieldValue::Color(ColorValue::Gradient {
            from: from.into(),
            to: to.into(),
            angle: Some(45),
            relative_to: Some("workspace-view".into()),
            color_space: Some("oklch longer hue".into()),
        })
    }

    fn read(text: &str, field: AppearanceField) -> FieldValue {
        parse_appearance(&config("appearance-read", text)).get(field)
    }

    fn edited(text: &str, changes: &[(AppearanceField, FieldValue)]) -> String {
        let out = edit_appearance(&config("appearance-edit", text), changes).unwrap();
        assert_niri_accepts("appearance-edit", &out);
        out
    }

    const LAYOUT: &str = r##"// top
layout {
    gaps 12.5 // roomy
    center-focused-column "on-overflow"
    preset-column-widths { proportion 0.5; }
    focus-ring {
        // Commented on
        width 1.5
        active-gradient from="#f00" to="#0f0" in="oklch longer hue"
        active-color 127 200 255 255
    }
    border { width 2; urgent-gradient from="red" to="blue"; urgent-color "green"; }
    shadow { softness 12.5; offset x=0.5; }
    struts { left 10.5; top -4; }
}
binds {
}
"##;

    #[test]
    fn values_are_read_like_niri_reads_them() {
        assert_eq!(read(LAYOUT, Gaps), FieldValue::Number(12.5));
        assert_eq!(read(LAYOUT, FocusRingWidth), FieldValue::Number(1.5));
        assert_eq!(read(LAYOUT, StrutsTop), FieldValue::OptionalNumber(Some(-4.0)));
        assert_eq!(read(LAYOUT, StrutsRight), FieldValue::OptionalNumber(None));
        assert_eq!(read(LAYOUT, ShadowOffsetX), FieldValue::Number(0.5));
        assert_eq!(read(LAYOUT, ShadowOffsetY), FieldValue::Number(0.0));
        assert_eq!(read("", ShadowOffsetY), FieldValue::Number(5.0));
        assert_eq!(
            read(LAYOUT, CenterFocusedColumn),
            FieldValue::Enum(crate::model::CenterFocusedColumn::OnOverflow)
        );
        // Gradients win over colors, in any order
        assert!(matches!(read(LAYOUT, BorderUrgentColor), FieldValue::Color(ColorValue::Gradient { .. })));
        let numeric = "layout { focus-ring { active-color 127 200 255 128; }; }";
        assert_eq!(read(numeric, FocusRingActiveColor), solid("#7fc8ff80"));

        for (text, on) in [
            ("", false),
            ("layout { border; }", true),
            ("layout { border { width 2; }; }", true),
            ("layout { border { off; }; }", false),
            ("layout { border { off; on; }; }", true),
        ] {
            assert_eq!(read(text, BorderEnabled), FieldValue::Boolean(on), "{text}");
        }
        for (text, on) in [
            ("", true),
            ("layout { focus-ring { off; }; }", false),
            ("layout { focus-ring { on; off; }; }", true),
        ] {
            assert_eq!(read(text, FocusRingEnabled), FieldValue::Boolean(on), "{text}");
        }
        for (text, on) in [
            ("", false),
            ("layout { shadow { softness 1; }; }", false),
            ("layout { shadow { on; }; }", true),
            ("layout { shadow { on; off; }; }", false),
        ] {
            assert_eq!(read(text, ShadowEnabled), FieldValue::Boolean(on), "{text}");
        }
    }

    #[test]
    fn each_edit_changes_only_its_own_text() {
        assert_eq!(edited(LAYOUT, &[]), LAYOUT);
        for (field, value, from, to) in [
            (Gaps, FieldValue::Number(8.0), "gaps 12.5", "gaps 8"),
            (FocusRingWidth, FieldValue::Number(2.25), "width 1.5", "width 2.25"),
            (StrutsLeft, FieldValue::OptionalNumber(None), "left 10.5; ", ""),
            (StrutsTop, FieldValue::OptionalNumber(Some(3.0)), "top -4", "top 3"),
            (StrutsRight, FieldValue::OptionalNumber(Some(3.0)), "top -4;", "top -4; right 3;"),
            (ShadowOffsetY, FieldValue::Number(5.0), "offset x=0.5", "offset x=0.5 y=5"),
            (ShadowEnabled, FieldValue::Boolean(true), "x=0.5;", "x=0.5; on;"),
            (BorderEnabled, FieldValue::Boolean(false), "\"green\";", "\"green\"; off;"),
            (
                FocusRingActiveColor,
                gradient("red", "#0f0"),
                "from=\"#f00\" to=\"#0f0\" in=",
                "from=\"red\" to=\"#0f0\" angle=45 relative-to=\"workspace-view\" in=",
            ),
            (BorderUrgentColor, solid("#abc"), "urgent-gradient from=\"red\" to=\"blue\"; urgent-color \"green\"", "urgent-color \"#abc\""),
        ] {
            assert_eq!(edited(LAYOUT, &[(field, value)]), LAYOUT.replace(from, to), "{field:?}");
        }
    }

    #[test]
    fn missing_blocks_are_created_with_only_what_is_needed() {
        assert_eq!(
            edited("prefer-no-csd\n", &[(Gaps, FieldValue::Number(0.5))]),
            "prefer-no-csd\n\nlayout {\n    gaps 0.5\n}\n"
        );
        assert_eq!(
            edited("layout {\n  gaps 1\n}\n", &[(ShadowColor, solid("#0005"))]),
            "layout {\n  gaps 1\n  shadow {\n      color \"#0005\"\n  }\n}\n"
        );
        // Changing the width of a border that is off must not switch it on
        let out = edited("layout {\n}\n", &[(BorderWidth, FieldValue::Number(2.0))]);
        assert_eq!(out, "layout {\n    border {\n        off\n        width 2\n    }\n}\n");
        assert_eq!(read(&out, BorderEnabled), FieldValue::Boolean(false));
        let out = edited(
            "",
            &[(BorderWidth, FieldValue::Number(2.0)), (BorderEnabled, FieldValue::Boolean(true))],
        );
        assert_eq!(out, "layout {\n    border {\n        width 2\n        on\n    }\n}\n");
    }

    #[test]
    fn switches_work_whatever_flags_are_there() {
        for (field, section) in
            [(FocusRingEnabled, "focus-ring"), (BorderEnabled, "border"), (ShadowEnabled, "shadow")]
        {
            for flags in ["", "on;", "off;", "on; off;", "off; on;"] {
                for on in [true, false] {
                    let text = format!("layout {{ {section} {{ {flags} }}; }}\n");
                    let out = edited(&text, &[(field, FieldValue::Boolean(on))]);
                    assert_eq!(read(&out, field), FieldValue::Boolean(on), "{text} -> {out}");
                }
            }
        }
    }

    #[test]
    fn every_field_survives_a_round_trip() {
        for section in AppearanceSection::all() {
            for &field in section.fields() {
                let value = match field.default_value() {
                    FieldValue::Boolean(b) => FieldValue::Boolean(!b),
                    FieldValue::Number(_) => FieldValue::Number(1.5),
                    FieldValue::OptionalNumber(_) => FieldValue::OptionalNumber(Some(-1.5)),
                    FieldValue::Enum(e) => FieldValue::Enum(e.next()),
                    FieldValue::Color(_) if field.supports_gradient() => gradient("#fff", "#000"),
                    FieldValue::Color(_) => solid("rgba(0, 0, 0, 0.5)"),
                };
                for text in ["", LAYOUT] {
                    let out = edited(text, &[(field, value.clone())]);
                    assert_eq!(read(&out, field), value, "{field:?}");
                    // And back again
                    let old = read(text, field);
                    assert_eq!(read(&edited(&out, &[(field, old.clone())]), field), old, "{field:?}");
                }
            }
        }
    }

    #[test]
    fn borders_from_included_files_are_not_switched_off() {
        let text = "include \"theme.kdl\"\n";
        let on = (BorderEnabled, FieldValue::Boolean(true));
        let changes = [on, (BorderWidth, FieldValue::Number(2.0))];
        assert!(edit_appearance(&config("border-include", text), &changes[1..]).is_err());
        let out = edit_appearance(&config("border-include", text), &changes).unwrap();
        assert!(!out.contains("off"), "{out}");
    }

    #[test]
    fn shadow_gradients_are_refused() {
        let changes = [(ShadowColor, gradient("#fff", "#000"))];
        assert!(edit_appearance(&config("shadow-gradient", LAYOUT), &changes).is_err());
    }
}
