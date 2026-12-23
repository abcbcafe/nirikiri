use std::collections::{BTreeMap, HashSet};
use std::fmt;

use super::TextInput;

/// A color value that can be either solid or a gradient
#[derive(Debug, Clone, PartialEq)]
pub enum ColorValue {
    Solid(String),
    Gradient {
        from: String,
        to: String,
        angle: Option<i32>,
        relative_to: Option<String>,
        color_space: Option<String>,
    },
}

impl fmt::Display for ColorValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ColorValue::Solid(color) => write!(f, "{color}"),
            ColorValue::Gradient { from, to, angle, relative_to, color_space } => {
                let mut parts = vec![format!("from={from}"), format!("to={to}")];
                if let Some(a) = angle {
                    parts.push(format!("angle={a}"));
                }
                if let Some(r) = relative_to {
                    parts.push(format!("relative-to={r}"));
                }
                if let Some(c) = color_space {
                    parts.push(format!("in={c}"));
                }
                write!(f, "gradient({})", parts.join(" "))
            }
        }
    }
}

/// When to center a focused column
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum CenterFocusedColumn {
    #[default]
    Never,
    Always,
    OnOverflow,
}

impl CenterFocusedColumn {
    pub fn as_str(&self) -> &'static str {
        match self {
            CenterFocusedColumn::Never => "never",
            CenterFocusedColumn::Always => "always",
            CenterFocusedColumn::OnOverflow => "on-overflow",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "never" => Some(CenterFocusedColumn::Never),
            "always" => Some(CenterFocusedColumn::Always),
            "on-overflow" => Some(CenterFocusedColumn::OnOverflow),
            _ => None,
        }
    }

    pub fn next(&self) -> Self {
        match self {
            CenterFocusedColumn::Never => CenterFocusedColumn::Always,
            CenterFocusedColumn::Always => CenterFocusedColumn::OnOverflow,
            CenterFocusedColumn::OnOverflow => CenterFocusedColumn::Never,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            CenterFocusedColumn::Never => CenterFocusedColumn::OnOverflow,
            CenterFocusedColumn::Always => CenterFocusedColumn::Never,
            CenterFocusedColumn::OnOverflow => CenterFocusedColumn::Always,
        }
    }
}

impl fmt::Display for CenterFocusedColumn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Sections in the appearance settings list
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppearanceSection {
    General,
    FocusRing,
    Border,
    Shadow,
    Struts,
}

impl AppearanceSection {
    pub fn all() -> &'static [AppearanceSection] {
        &[
            AppearanceSection::General,
            AppearanceSection::FocusRing,
            AppearanceSection::Border,
            AppearanceSection::Shadow,
            AppearanceSection::Struts,
        ]
    }

    pub fn name(&self) -> &'static str {
        match self {
            AppearanceSection::General => "General",
            AppearanceSection::FocusRing => "Focus Ring",
            AppearanceSection::Border => "Border",
            AppearanceSection::Shadow => "Shadow",
            AppearanceSection::Struts => "Struts",
        }
    }

    pub fn fields(&self) -> &'static [AppearanceField] {
        match self {
            AppearanceSection::General => &[
                AppearanceField::Gaps,
                AppearanceField::CenterFocusedColumn,
            ],
            AppearanceSection::FocusRing => &[
                AppearanceField::FocusRingEnabled,
                AppearanceField::FocusRingWidth,
                AppearanceField::FocusRingActiveColor,
                AppearanceField::FocusRingInactiveColor,
            ],
            AppearanceSection::Border => &[
                AppearanceField::BorderEnabled,
                AppearanceField::BorderWidth,
                AppearanceField::BorderActiveColor,
                AppearanceField::BorderInactiveColor,
                AppearanceField::BorderUrgentColor,
            ],
            AppearanceSection::Shadow => &[
                AppearanceField::ShadowEnabled,
                AppearanceField::ShadowDrawBehindWindow,
                AppearanceField::ShadowSoftness,
                AppearanceField::ShadowSpread,
                AppearanceField::ShadowOffsetX,
                AppearanceField::ShadowOffsetY,
                AppearanceField::ShadowColor,
            ],
            AppearanceSection::Struts => &[
                AppearanceField::StrutsLeft,
                AppearanceField::StrutsRight,
                AppearanceField::StrutsTop,
                AppearanceField::StrutsBottom,
            ],
        }
    }
}

/// Individual fields that can be edited
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppearanceField {
    // General
    Gaps,
    CenterFocusedColumn,
    // Focus Ring
    FocusRingEnabled,
    FocusRingWidth,
    FocusRingActiveColor,
    FocusRingInactiveColor,
    // Border
    BorderEnabled,
    BorderWidth,
    BorderActiveColor,
    BorderInactiveColor,
    BorderUrgentColor,
    // Shadow
    ShadowEnabled,
    ShadowDrawBehindWindow,
    ShadowSoftness,
    ShadowSpread,
    ShadowOffsetX,
    ShadowOffsetY,
    ShadowColor,
    // Struts
    StrutsLeft,
    StrutsRight,
    StrutsTop,
    StrutsBottom,
}

impl AppearanceField {
    /// The setting's name, which for most is also its name in the config
    pub fn name(&self) -> &'static str {
        match self {
            AppearanceField::Gaps => "gaps",
            AppearanceField::CenterFocusedColumn => "center-focused-column",
            AppearanceField::FocusRingEnabled => "enabled",
            AppearanceField::FocusRingWidth => "width",
            AppearanceField::FocusRingActiveColor => "active-color",
            AppearanceField::FocusRingInactiveColor => "inactive-color",
            AppearanceField::BorderEnabled => "enabled",
            AppearanceField::BorderWidth => "width",
            AppearanceField::BorderActiveColor => "active-color",
            AppearanceField::BorderInactiveColor => "inactive-color",
            AppearanceField::BorderUrgentColor => "urgent-color",
            AppearanceField::ShadowEnabled => "enabled",
            AppearanceField::ShadowDrawBehindWindow => "draw-behind-window",
            AppearanceField::ShadowSoftness => "softness",
            AppearanceField::ShadowSpread => "spread",
            AppearanceField::ShadowOffsetX => "offset x",
            AppearanceField::ShadowOffsetY => "offset y",
            AppearanceField::ShadowColor => "color",
            AppearanceField::StrutsLeft => "left",
            AppearanceField::StrutsRight => "right",
            AppearanceField::StrutsTop => "top",
            AppearanceField::StrutsBottom => "bottom",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            AppearanceField::Gaps => "Gap size between windows in logical pixels",
            AppearanceField::CenterFocusedColumn => "When to center the focused column: never, always, or on-overflow",
            AppearanceField::FocusRingEnabled => "Draw a ring around the focused window (on by default)",
            AppearanceField::FocusRingWidth => "Width of the focus ring in logical pixels",
            AppearanceField::FocusRingActiveColor => "Color of the focus ring on the active monitor",
            AppearanceField::FocusRingInactiveColor => "Color of the focus ring on inactive monitors",
            AppearanceField::BorderEnabled => "Draw a border around every window (off by default)",
            AppearanceField::BorderWidth => "Width of the border in logical pixels",
            AppearanceField::BorderActiveColor => "Color of the border on the active window",
            AppearanceField::BorderInactiveColor => "Color of the border on inactive windows",
            AppearanceField::BorderUrgentColor => "Color of the border for urgent windows",
            AppearanceField::ShadowEnabled => "Draw drop shadows for windows (off by default)",
            AppearanceField::ShadowDrawBehindWindow => "Draw shadow behind the window (fixes CSD corners)",
            AppearanceField::ShadowSoftness => "Shadow blur radius in logical pixels",
            AppearanceField::ShadowSpread => "Shadow expansion in logical pixels",
            AppearanceField::ShadowOffsetX => "Horizontal shadow offset in logical pixels",
            AppearanceField::ShadowOffsetY => "Vertical shadow offset in logical pixels",
            AppearanceField::ShadowColor => "Shadow color (supports alpha, e.g. #0007)",
            AppearanceField::StrutsLeft => "Left strut (outer gap) in logical pixels",
            AppearanceField::StrutsRight => "Right strut (outer gap) in logical pixels",
            AppearanceField::StrutsTop => "Top strut (outer gap) in logical pixels",
            AppearanceField::StrutsBottom => "Bottom strut (outer gap) in logical pixels",
        }
    }

    pub fn section(&self) -> AppearanceSection {
        match self {
            AppearanceField::Gaps | AppearanceField::CenterFocusedColumn => AppearanceSection::General,
            AppearanceField::FocusRingEnabled
            | AppearanceField::FocusRingWidth
            | AppearanceField::FocusRingActiveColor
            | AppearanceField::FocusRingInactiveColor => AppearanceSection::FocusRing,
            AppearanceField::BorderEnabled
            | AppearanceField::BorderWidth
            | AppearanceField::BorderActiveColor
            | AppearanceField::BorderInactiveColor
            | AppearanceField::BorderUrgentColor => AppearanceSection::Border,
            AppearanceField::ShadowEnabled
            | AppearanceField::ShadowDrawBehindWindow
            | AppearanceField::ShadowSoftness
            | AppearanceField::ShadowSpread
            | AppearanceField::ShadowOffsetX
            | AppearanceField::ShadowOffsetY
            | AppearanceField::ShadowColor => AppearanceSection::Shadow,
            AppearanceField::StrutsLeft
            | AppearanceField::StrutsRight
            | AppearanceField::StrutsTop
            | AppearanceField::StrutsBottom => AppearanceSection::Struts,
        }
    }

    pub fn is_color(&self) -> bool {
        matches!(
            self,
            AppearanceField::FocusRingActiveColor
                | AppearanceField::FocusRingInactiveColor
                | AppearanceField::BorderActiveColor
                | AppearanceField::BorderInactiveColor
                | AppearanceField::BorderUrgentColor
                | AppearanceField::ShadowColor
        )
    }

    /// niri has no gradient for shadows
    pub fn supports_gradient(&self) -> bool {
        self.is_color() && *self != AppearanceField::ShadowColor
    }

    /// The values niri accepts, for fields that are numbers
    pub fn number_range(&self) -> Option<(f64, f64)> {
        match self {
            AppearanceField::Gaps
            | AppearanceField::FocusRingWidth
            | AppearanceField::BorderWidth => Some((0.0, 65535.0)),
            AppearanceField::ShadowSoftness => Some((0.0, 1024.0)),
            AppearanceField::ShadowSpread => Some((-1024.0, 1024.0)),
            AppearanceField::ShadowOffsetX
            | AppearanceField::ShadowOffsetY
            | AppearanceField::StrutsLeft
            | AppearanceField::StrutsRight
            | AppearanceField::StrutsTop
            | AppearanceField::StrutsBottom => Some((-65535.0, 65535.0)),
            _ => None,
        }
    }

    /// What niri uses when the config does not set this field
    pub fn default_value(&self) -> FieldValue {
        let color = |c: &str| FieldValue::Color(ColorValue::Solid(c.to_string()));
        match self {
            AppearanceField::Gaps => FieldValue::Number(16.0),
            AppearanceField::CenterFocusedColumn => FieldValue::Enum(CenterFocusedColumn::Never),
            AppearanceField::FocusRingEnabled => FieldValue::Boolean(true),
            AppearanceField::FocusRingWidth => FieldValue::Number(4.0),
            AppearanceField::FocusRingActiveColor => color("#7fc8ff"),
            AppearanceField::FocusRingInactiveColor => color("#505050"),
            AppearanceField::BorderEnabled => FieldValue::Boolean(false),
            AppearanceField::BorderWidth => FieldValue::Number(4.0),
            AppearanceField::BorderActiveColor => color("#ffc87f"),
            AppearanceField::BorderInactiveColor => color("#505050"),
            AppearanceField::BorderUrgentColor => color("#9b0000"),
            AppearanceField::ShadowEnabled => FieldValue::Boolean(false),
            AppearanceField::ShadowDrawBehindWindow => FieldValue::Boolean(false),
            AppearanceField::ShadowSoftness => FieldValue::Number(30.0),
            AppearanceField::ShadowSpread => FieldValue::Number(5.0),
            AppearanceField::ShadowOffsetX => FieldValue::Number(0.0),
            AppearanceField::ShadowOffsetY => FieldValue::Number(5.0),
            AppearanceField::ShadowColor => color("#0007"),
            AppearanceField::StrutsLeft
            | AppearanceField::StrutsRight
            | AppearanceField::StrutsTop
            | AppearanceField::StrutsBottom => FieldValue::OptionalNumber(None),
        }
    }

    /// Parse typed text for a number field. Struts may be empty, meaning not set.
    fn parse_number(&self, text: &str) -> Result<FieldValue, String> {
        let text = text.trim();
        let optional = matches!(self.default_value(), FieldValue::OptionalNumber(_));
        if optional && text.is_empty() {
            return Ok(FieldValue::OptionalNumber(None));
        }
        let (min, max) = self.number_range().ok_or("This setting is not a number")?;
        let n: f64 = text.parse().map_err(|_| format!("\"{text}\" is not a number"))?;
        if !(min..=max).contains(&n) {
            return Err(format!("Must be between {min} and {max}"));
        }
        Ok(if optional { FieldValue::OptionalNumber(Some(n)) } else { FieldValue::Number(n) })
    }
}

/// Type of value being edited
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Boolean(bool),
    Number(f64),
    OptionalNumber(Option<f64>),
    Enum(CenterFocusedColumn),
    Color(ColorValue),
}

impl fmt::Display for FieldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FieldValue::Boolean(b) => write!(f, "{}", if *b { "on" } else { "off" }),
            FieldValue::Number(n) | FieldValue::OptionalNumber(Some(n)) => write!(f, "{n}"),
            FieldValue::OptionalNumber(None) => write!(f, "(not set)"),
            FieldValue::Enum(e) => write!(f, "{e}"),
            FieldValue::Color(c) => write!(f, "{c}"),
        }
    }
}

/// The appearance settings found in the config
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppearanceSettings {
    values: BTreeMap<AppearanceField, FieldValue>,
}

impl AppearanceSettings {
    pub fn new(values: impl Iterator<Item = (AppearanceField, FieldValue)>) -> Self {
        Self { values: values.collect() }
    }

    /// The value from the config, or niri's default
    pub fn get(&self, field: AppearanceField) -> FieldValue {
        self.values.get(&field).cloned().unwrap_or_else(|| field.default_value())
    }

    /// Whether the config sets this field
    pub fn is_set(&self, field: AppearanceField) -> bool {
        self.values.contains_key(&field)
    }
}

/// Which field is focused in a color/gradient editor
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColorEditField {
    ColorType, // Solid vs Gradient selector
    SolidColor,
    GradientFrom,
    GradientTo,
    GradientAngle,
    GradientRelativeTo,
}

/// State for editing a color (solid or gradient)
#[derive(Debug, Clone)]
pub struct ColorEditState {
    pub is_gradient: bool,
    allow_gradient: bool,
    pub focused_field: ColorEditField,
    pub solid: TextInput,
    pub from: TextInput,
    pub to: TextInput,
    pub angle: TextInput,
    pub relative_to_workspace: bool,
    /// Not editable here, but kept
    color_space: Option<String>,
}

impl ColorEditState {
    pub fn new(color: &ColorValue, allow_gradient: bool) -> Self {
        let mut state = Self {
            is_gradient: false,
            allow_gradient,
            focused_field: ColorEditField::SolidColor,
            solid: TextInput::default(),
            from: TextInput::default(),
            to: TextInput::default(),
            angle: TextInput::default(),
            relative_to_workspace: false,
            color_space: None,
        };
        match color {
            ColorValue::Solid(color) => state.solid = TextInput::new(&**color),
            ColorValue::Gradient { from, to, angle, relative_to, color_space } => {
                state.is_gradient = true;
                state.focused_field = ColorEditField::GradientFrom;
                state.from = TextInput::new(&**from);
                state.to = TextInput::new(&**to);
                state.angle = TextInput::new(angle.map(|a| a.to_string()).unwrap_or_default());
                state.relative_to_workspace = relative_to.as_deref() == Some("workspace-view");
                state.color_space = color_space.clone();
            }
        }
        state
    }

    pub fn allows_gradient(&self) -> bool {
        self.allow_gradient
    }

    fn fields(&self) -> &'static [ColorEditField] {
        use ColorEditField::*;
        match (self.is_gradient, self.allow_gradient) {
            (true, _) => &[ColorType, GradientFrom, GradientTo, GradientAngle, GradientRelativeTo],
            (false, true) => &[ColorType, SolidColor],
            (false, false) => &[SolidColor],
        }
    }

    pub fn focus_next(&mut self, forward: bool) {
        let fields = self.fields();
        let current = fields.iter().position(|f| *f == self.focused_field).unwrap_or(0);
        let step = if forward { 1 } else { fields.len() - 1 };
        self.focused_field = fields[(current + step) % fields.len()];
    }

    pub fn focused_input(&mut self) -> Option<&mut TextInput> {
        match self.focused_field {
            ColorEditField::SolidColor => Some(&mut self.solid),
            ColorEditField::GradientFrom => Some(&mut self.from),
            ColorEditField::GradientTo => Some(&mut self.to),
            ColorEditField::GradientAngle => Some(&mut self.angle),
            ColorEditField::ColorType | ColorEditField::GradientRelativeTo => None,
        }
    }

    /// Change the focused field, if it is a choice rather than text
    pub fn cycle_choice(&mut self) {
        match self.focused_field {
            ColorEditField::ColorType if self.allow_gradient => {
                self.is_gradient = !self.is_gradient;
                // Start from the color that was there
                if self.is_gradient && self.from.is_empty() {
                    self.from = TextInput::new(self.solid.text());
                } else if !self.is_gradient && self.solid.is_empty() {
                    self.solid = TextInput::new(self.from.text());
                }
            }
            ColorEditField::GradientRelativeTo => {
                self.relative_to_workspace = !self.relative_to_workspace;
            }
            _ => {}
        }
    }

    pub fn to_color_value(&self) -> Result<ColorValue, String> {
        if !self.is_gradient {
            return Ok(ColorValue::Solid(check_color(&self.solid)?));
        }
        let angle = match self.angle.text().trim() {
            "" => None,
            text => Some(
                text.parse::<i16>()
                    .map_err(|_| "The angle must be a whole number of degrees".to_string())?
                    .into(),
            ),
        };
        Ok(ColorValue::Gradient {
            from: check_color(&self.from)?,
            to: check_color(&self.to)?,
            angle,
            relative_to: self.relative_to_workspace.then(|| "workspace-view".to_string()),
            color_space: self.color_space.clone(),
        })
    }
}

/// Catch mistyped hex colors early. Other CSS colors are left for niri to check on save.
fn check_color(input: &TextInput) -> Result<String, String> {
    let color = input.text().trim();
    if color.is_empty() {
        return Err("A color is required, e.g. #7fc8ff".into());
    }
    if let Some(hex) = color.strip_prefix('#') {
        let valid = matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
        if !valid {
            return Err(format!("{color} is not a valid color, e.g. #7fc8ff"));
        }
    }
    Ok(color.to_string())
}

/// What an open edit dialog contains
#[derive(Debug, Clone)]
pub enum AppearanceEditor {
    Number(TextInput),
    Color(ColorEditState),
}

/// State for editing an appearance setting
#[derive(Debug, Clone)]
pub struct AppearanceEditMode {
    pub field: AppearanceField,
    pub editor: AppearanceEditor,
}

impl AppearanceEditMode {
    pub fn focused_input(&mut self) -> Option<&mut TextInput> {
        match &mut self.editor {
            AppearanceEditor::Number(input) => Some(input),
            AppearanceEditor::Color(color) => color.focused_input(),
        }
    }
}

/// A list item in the appearance settings list
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppearanceListItem {
    SectionHeader(AppearanceSection),
    Field(AppearanceField),
}

/// View model for the appearance category
#[derive(Debug, Default)]
pub struct AppearanceViewModel {
    /// As in the config
    pub settings: AppearanceSettings,
    /// Unsaved changes
    pub changes: BTreeMap<AppearanceField, FieldValue>,
    pub selected_index: usize,
    pub scroll_offset: usize,
    pub collapsed_sections: HashSet<AppearanceSection>,
    pub edit_mode: Option<AppearanceEditMode>,
}

impl AppearanceViewModel {
    /// Get the list of visible items (respecting collapsed sections)
    pub fn visible_items(&self) -> Vec<AppearanceListItem> {
        let mut items = Vec::new();
        for section in AppearanceSection::all() {
            items.push(AppearanceListItem::SectionHeader(*section));
            if !self.collapsed_sections.contains(section) {
                items.extend(section.fields().iter().map(|f| AppearanceListItem::Field(*f)));
            }
        }
        items
    }

    /// Get the currently selected item
    pub fn selected_item(&self) -> Option<AppearanceListItem> {
        self.visible_items().get(self.selected_index).copied()
    }

    pub fn selected_field(&self) -> Option<AppearanceField> {
        match self.selected_item()? {
            AppearanceListItem::Field(field) => Some(field),
            AppearanceListItem::SectionHeader(_) => None,
        }
    }

    /// Select next item
    pub fn select_next(&mut self) {
        self.selected_index = (self.selected_index + 1) % self.visible_items().len();
    }

    /// Select previous item
    pub fn select_prev(&mut self) {
        let count = self.visible_items().len();
        self.selected_index = (self.selected_index + count - 1) % count;
    }

    /// Toggle the selected section if it's a section header
    pub fn toggle_selected_section(&mut self) {
        if let Some(AppearanceListItem::SectionHeader(section)) = self.selected_item() {
            if !self.collapsed_sections.remove(&section) {
                self.collapsed_sections.insert(section);
            }
        }
    }

    /// Update scroll offset for visible area
    pub fn update_scroll(&mut self, visible_height: usize) {
        self.scroll_offset =
            super::scroll_to(self.scroll_offset, self.selected_index, visible_height);
    }

    /// Check if there are pending changes
    pub fn has_pending_changes(&self) -> bool {
        !self.changes.is_empty()
    }

    /// Get the current value for a field, including unsaved changes
    pub fn value(&self, field: AppearanceField) -> FieldValue {
        self.changes.get(&field).cloned().unwrap_or_else(|| self.settings.get(field))
    }

    fn set(&mut self, field: AppearanceField, value: FieldValue) {
        if value == self.settings.get(field) {
            self.changes.remove(&field);
        } else {
            self.changes.insert(field, value);
        }
    }

    /// Check if a field has been modified
    pub fn is_field_modified(&self, field: AppearanceField) -> bool {
        self.changes.contains_key(&field)
    }

    /// Change the selected switch or choice. Does nothing on other fields.
    pub fn cycle_selected(&mut self, forward: bool) {
        if let Some(field) = self.selected_field() {
            match self.value(field) {
                FieldValue::Boolean(b) => self.set(field, FieldValue::Boolean(!b)),
                FieldValue::Enum(e) => {
                    self.set(field, FieldValue::Enum(if forward { e.next() } else { e.prev() }));
                }
                _ => {}
            }
        }
    }

    /// Add to the selected number, within what niri accepts
    pub fn adjust_selected(&mut self, amount: f64) {
        let Some(field) = self.selected_field() else {
            return;
        };
        let Some((min, max)) = field.number_range() else {
            return;
        };
        // Rounded so that 4.1 - 1 does not become 3.0999999999999996
        let adjust = |n: f64| (((n + amount) * 1e6).round() / 1e6).clamp(min, max);
        match self.value(field) {
            FieldValue::Number(n) => self.set(field, FieldValue::Number(adjust(n))),
            FieldValue::OptionalNumber(n) => {
                let n = adjust(n.unwrap_or(0.0));
                self.set(field, FieldValue::OptionalNumber(Some(n)));
            }
            _ => {}
        }
    }

    /// Open the edit dialog for the selected field, or change it directly if it is a choice
    pub fn start_edit(&mut self) {
        let Some(field) = self.selected_field() else {
            return self.toggle_selected_section();
        };
        let editor = match self.value(field) {
            FieldValue::Boolean(_) | FieldValue::Enum(_) => return self.cycle_selected(true),
            FieldValue::OptionalNumber(None) => AppearanceEditor::Number(TextInput::default()),
            FieldValue::Number(n) | FieldValue::OptionalNumber(Some(n)) => {
                AppearanceEditor::Number(TextInput::new(n.to_string()))
            }
            FieldValue::Color(color) => {
                AppearanceEditor::Color(ColorEditState::new(&color, field.supports_gradient()))
            }
        };
        self.edit_mode = Some(AppearanceEditMode { field, editor });
    }

    /// Turn the open edit dialog into a pending change. The dialog stays open on errors.
    pub fn confirm_edit(&mut self) -> Result<(), String> {
        let Some(edit) = &self.edit_mode else {
            return Ok(());
        };
        let field = edit.field;
        let value = match &edit.editor {
            AppearanceEditor::Number(input) => field.parse_number(input.text())?,
            AppearanceEditor::Color(color) => FieldValue::Color(color.to_color_value()?),
        };
        self.set(field, value);
        self.edit_mode = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(field: AppearanceField) -> AppearanceViewModel {
        let mut vm = AppearanceViewModel::default();
        let item = AppearanceListItem::Field(field);
        vm.selected_index = vm.visible_items().iter().position(|i| *i == item).unwrap();
        vm
    }

    fn typed(field: AppearanceField, text: &str) -> Result<FieldValue, String> {
        let mut vm = view(field);
        vm.edit_mode = Some(AppearanceEditMode {
            field,
            editor: AppearanceEditor::Number(TextInput::new(text)),
        });
        vm.confirm_edit().map(|()| vm.value(field))
    }

    #[test]
    fn collapsing_a_section_hides_its_fields() {
        let mut vm = AppearanceViewModel::default();
        let count = vm.visible_items().len();
        vm.toggle_selected_section();
        assert_eq!(vm.visible_items().len(), count - AppearanceSection::General.fields().len());
        vm.toggle_selected_section();
        assert_eq!(vm.visible_items().len(), count);
    }

    #[test]
    fn typed_numbers_are_checked() {
        use AppearanceField::*;
        assert_eq!(typed(Gaps, " 12.5 "), Ok(FieldValue::Number(12.5)));
        assert_eq!(typed(StrutsLeft, "-8"), Ok(FieldValue::OptionalNumber(Some(-8.0))));
        assert_eq!(typed(StrutsLeft, ""), Ok(FieldValue::OptionalNumber(None)));
        for (field, text) in
            [(Gaps, "-1"), (Gaps, ""), (Gaps, "NaN"), (Gaps, "inf"), (ShadowSoftness, "1025")]
        {
            assert!(typed(field, text).is_err(), "{field:?} {text}");
        }
    }

    #[test]
    fn adjusting_stays_in_range_and_undoes_itself() {
        let mut vm = view(AppearanceField::Gaps);
        vm.adjust_selected(1.0);
        assert_eq!(vm.value(AppearanceField::Gaps), FieldValue::Number(17.0));
        vm.adjust_selected(-1.0);
        assert!(!vm.has_pending_changes());
        vm.adjust_selected(-100.0);
        assert_eq!(vm.value(AppearanceField::Gaps), FieldValue::Number(0.0));
    }

    #[test]
    fn unchanged_gradients_stay_the_same() {
        let gradient = ColorValue::Gradient {
            from: "#f00".into(),
            to: "rgb(0 255 0)".into(),
            angle: Some(45),
            relative_to: Some("workspace-view".into()),
            color_space: Some("oklch longer hue".into()),
        };
        assert_eq!(ColorEditState::new(&gradient, true).to_color_value(), Ok(gradient));
    }

    #[test]
    fn shadows_offer_no_gradient() {
        let mut vm = view(AppearanceField::ShadowColor);
        vm.start_edit();
        let Some(AppearanceEditMode { editor: AppearanceEditor::Color(state), .. }) =
            &mut vm.edit_mode
        else {
            panic!("expected a color editor");
        };
        state.focus_next(true);
        state.cycle_choice();
        assert_eq!(state.focused_field, ColorEditField::SolidColor);
        assert!(!state.is_gradient);
    }

    #[test]
    fn mistyped_colors_are_refused() {
        for bad in ["", "#12", "#ggg", "#1234567"] {
            assert!(check_color(&TextInput::new(bad)).is_err(), "{bad}");
        }
        for good in ["#abc", "#AABBCCDD", "red", "rgba(0, 0, 0, 0.5)"] {
            assert!(check_color(&TextInput::new(good)).is_ok(), "{good}");
        }
    }
}
