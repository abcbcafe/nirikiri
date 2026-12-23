use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::TextInput;

/// Split a combo such as `Mod+Shift+T` into a form where equal combos compare equal.
/// Accepts the same modifiers as niri.
fn normalize_combo(combo: &str) -> Result<(BTreeSet<&'static str>, String), String> {
    let mut parts: Vec<&str> = combo.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    if key.is_empty() {
        return Err("The key combo needs a key, e.g. Mod+T (use \"plus\" for the + key)".into());
    }
    let mut modifiers = BTreeSet::new();
    for part in parts {
        modifiers.insert(match part.trim().to_ascii_lowercase().as_str() {
            "mod" => "mod",
            "ctrl" | "control" => "ctrl",
            "shift" => "shift",
            "alt" => "alt",
            "super" | "win" => "super",
            "iso_level3_shift" | "mod5" => "level3",
            "iso_level5_shift" | "mod3" => "level5",
            _ => return Err(format!("Unknown modifier \"{part}\" in the key combo")),
        });
    }
    Ok((modifiers, key.to_ascii_lowercase()))
}

/// Properties that can be set on a keybinding
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BindingProperties {
    pub repeat: Option<bool>,            // defaults to true
    pub cooldown_ms: Option<i128>,       // delay between repeats
    pub allow_when_locked: Option<bool>, // allow when screen locked
}

/// Action to perform when a keybinding is triggered
#[derive(Debug, Clone, PartialEq)]
pub enum BindingAction {
    /// Run a command with arguments: spawn "cmd" "arg1" "arg2"
    Spawn(Vec<String>),
    /// Run a shell command: spawn-sh "command"
    SpawnSh(String),
    /// Any other action: close-window, focus-workspace 1, quit skip-confirmation=true
    BuiltIn { name: String, args: Vec<ActionArg> },
}

/// An argument or property of a built-in action
#[derive(Debug, Clone, PartialEq)]
pub struct ActionArg {
    pub name: Option<String>,
    pub value: ActionValue,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionValue {
    Int(i128),
    Float(f64),
    Bool(bool),
    Null,
    String(String),
}

impl ActionValue {
    /// Interpret an unquoted word.
    fn from_word(word: &str) -> Self {
        let numeric = word
            .strip_prefix('-')
            .unwrap_or(word)
            .starts_with(|c: char| c.is_ascii_digit());
        match word {
            "true" => ActionValue::Bool(true),
            "false" => ActionValue::Bool(false),
            "null" => ActionValue::Null,
            _ if numeric => {
                if let Ok(n) = word.parse() {
                    ActionValue::Int(n)
                } else if let Ok(n) = word.parse() {
                    ActionValue::Float(n)
                } else {
                    ActionValue::String(word.to_string())
                }
            }
            _ => ActionValue::String(word.to_string()),
        }
    }
}

impl fmt::Display for ActionValue {
    /// Quotes strings only when they would otherwise be read back as something else.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ActionValue::Int(n) => write!(f, "{n}"),
            ActionValue::Float(n) => write!(f, "{n:?}"),
            ActionValue::Bool(b) => write!(f, "{b}"),
            ActionValue::Null => write!(f, "null"),
            ActionValue::String(s) => {
                let plain = !s.is_empty()
                    && !s.contains(|c: char| c.is_whitespace() || "\"\\=".contains(c))
                    && ActionValue::from_word(s) == *self;
                if plain {
                    write!(f, "{s}")
                } else {
                    write!(f, "\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
                }
            }
        }
    }
}

impl fmt::Display for ActionArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            write!(f, "{name}=")?;
        }
        write!(f, "{}", self.value)
    }
}

impl fmt::Display for BindingAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BindingAction::Spawn(_) => write!(f, "spawn {}", self.input_text()),
            BindingAction::SpawnSh(_) => write!(f, "spawn-sh {}", self.input_text()),
            BindingAction::BuiltIn { .. } => write!(f, "{}", self.input_text()),
        }
    }
}

impl BindingAction {
    /// The text shown in the edit dialog. `parse_input` turns it back into the same action.
    pub fn input_text(&self) -> String {
        match self {
            BindingAction::Spawn(args) => {
                args.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" ")
            }
            BindingAction::SpawnSh(cmd) => cmd.clone(),
            BindingAction::BuiltIn { name, args } => {
                let mut text = name.clone();
                for arg in args {
                    text.push_str(&format!(" {arg}"));
                }
                text
            }
        }
    }

    pub fn parse_input(kind: ActionType, text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Err("An action is required".into());
        }
        match kind {
            ActionType::Spawn => shell_split(text).map(BindingAction::Spawn),
            ActionType::SpawnSh => Ok(BindingAction::SpawnSh(text.to_string())),
            ActionType::BuiltIn => parse_built_in(text),
        }
    }

    pub fn action_type(&self) -> ActionType {
        match self {
            BindingAction::Spawn(_) => ActionType::Spawn,
            BindingAction::SpawnSh(_) => ActionType::SpawnSh,
            BindingAction::BuiltIn { .. } => ActionType::BuiltIn,
        }
    }

    /// Get a short description for display in the list
    pub fn short_description(&self) -> String {
        match self {
            BindingAction::Spawn(args) => match args.first() {
                Some(cmd) => {
                    // Get just the command name (not full path)
                    let cmd_name = cmd.rsplit('/').next().unwrap_or(cmd);
                    if args.len() > 1 {
                        format!("{cmd_name} ...")
                    } else {
                        cmd_name.to_string()
                    }
                }
                None => "spawn".to_string(),
            },
            BindingAction::SpawnSh(_) | BindingAction::BuiltIn { .. } => self.input_text(),
        }
    }

    /// Get the action category for grouping
    pub fn category(&self) -> &'static str {
        match self {
            BindingAction::Spawn(_) | BindingAction::SpawnSh(_) => "Program Execution",
            BindingAction::BuiltIn { name, .. } => match name.as_str() {
                "close-window" | "quit" | "power-off-monitors" => "Window Management",
                a if a.starts_with("focus-") => "Focus",
                a if a.starts_with("move-") => "Movement",
                a if a.starts_with("set-") => "Layout",
                a if a.starts_with("switch-") => "Workspace",
                a if a.starts_with("consume-") || a.starts_with("expel-") => "Column",
                "screenshot" | "screenshot-screen" | "screenshot-window" => "Screenshot",
                _ => "Other",
            },
        }
    }
}

/// Quote a command argument so that `shell_split` reads it back unchanged.
fn shell_quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains(|c: char| c.is_whitespace() || "'\"\\".contains(c)) {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

/// Split a command into arguments using shell quoting rules. Nothing is expanded.
fn shell_split(text: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current: Option<String> = None;
    let mut chars = text.chars().peekable();
    let unclosed = || "The command has an unclosed quote".to_string();

    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => args.extend(current.take()),
            '\'' => {
                let arg = current.get_or_insert_default();
                loop {
                    match chars.next().ok_or_else(unclosed)? {
                        '\'' => break,
                        c => arg.push(c),
                    }
                }
            }
            '"' => {
                let arg = current.get_or_insert_default();
                loop {
                    match chars.next().ok_or_else(unclosed)? {
                        '"' => break,
                        '\\' if matches!(chars.peek(), Some('"' | '\\')) => {
                            arg.extend(chars.next());
                        }
                        c => arg.push(c),
                    }
                }
            }
            '\\' => {
                let c = chars.next().ok_or("The command ends with a lone backslash")?;
                current.get_or_insert_default().push(c);
            }
            c => current.get_or_insert_default().push(c),
        }
    }
    args.extend(current);
    Ok(args)
}

/// Actions whose argument niri only accepts as a string, even when it looks like a number.
fn takes_string(action: &str) -> bool {
    matches!(
        action,
        "set-column-width"
            | "set-window-width"
            | "set-window-height"
            | "set-column-display"
            | "set-workspace-name"
            | "set-dynamic-cast-monitor"
            | "switch-layout"
            | "focus-monitor"
            | "move-window-to-monitor"
            | "move-column-to-monitor"
            | "move-workspace-to-monitor"
    )
}

/// Parse `action arg name=value "quoted arg"`.
fn parse_built_in(text: &str) -> Result<BindingAction, String> {
    let text = text.trim();
    let (name, mut rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(format!("\"{name}\" is not an action name"));
    }
    match name {
        "spawn" => return Err("To run a command, set the type to Run Command".into()),
        "spawn-sh" => return Err("To run a command, set the type to Shell Command".into()),
        _ => {}
    }

    let mut args = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }

        let word_end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
        let prop = rest[..word_end].split_once('=').map(|(name, _)| name);
        if let Some(prop) = prop {
            if prop.is_empty() {
                return Err("Expected a name before =".into());
            }
            rest = &rest[prop.len() + 1..];
        }

        let value = if let Some(quoted) = rest.strip_prefix('"') {
            let mut value = String::new();
            let mut chars = quoted.char_indices();
            loop {
                match chars.next().ok_or("The action has an unclosed quote")? {
                    (_, '\\') => value.extend(chars.next().map(|(_, c)| c)),
                    (end, '"') => {
                        rest = &quoted[end + 1..];
                        break;
                    }
                    (_, c) => value.push(c),
                }
            }
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                return Err("Expected a space after the closing quote".into());
            }
            ActionValue::String(value)
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let word = &rest[..end];
            if word.is_empty() || word.contains('"') {
                return Err("Misplaced quote or missing value in the action".into());
            }
            rest = &rest[end..];
            if prop.is_none() && takes_string(name) {
                ActionValue::String(word.to_string())
            } else {
                ActionValue::from_word(word)
            }
        };
        args.push(ActionArg { name: prop.map(str::to_string), value });
    }
    Ok(BindingAction::BuiltIn { name: name.to_string(), args })
}

/// A single keybinding entry
#[derive(Debug, Clone, PartialEq)]
pub struct Keybinding {
    /// Exactly as written in the config, e.g. "Mod+Shift+T"
    pub combo: String,
    pub properties: BindingProperties,
    pub action: BindingAction,
}

impl Keybinding {
    /// Check if this keybinding matches a search query
    pub fn matches_search(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        self.combo.to_lowercase().contains(&query)
            || self.action.to_string().to_lowercase().contains(&query)
    }

    /// Check what niri would reject, so that mistakes are reported while editing.
    fn validate(&self) -> Result<(), String> {
        normalize_combo(&self.combo)?;
        let spawns = !matches!(self.action, BindingAction::BuiltIn { .. });
        if self.properties.allow_when_locked.is_some() && !spawns {
            return Err("allow-when-locked only works with commands; set it to default".into());
        }
        Ok(())
    }
}

/// Which field is being edited in edit mode
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum EditField {
    #[default]
    KeyCombo,
    ActionType,
    ActionValue,
    Repeat,
    AllowWhenLocked,
}

impl EditField {
    pub fn next(&self) -> Self {
        match self {
            EditField::KeyCombo => EditField::ActionType,
            EditField::ActionType => EditField::ActionValue,
            EditField::ActionValue => EditField::Repeat,
            EditField::Repeat => EditField::AllowWhenLocked,
            EditField::AllowWhenLocked => EditField::KeyCombo,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            EditField::KeyCombo => EditField::AllowWhenLocked,
            EditField::ActionType => EditField::KeyCombo,
            EditField::ActionValue => EditField::ActionType,
            EditField::Repeat => EditField::ActionValue,
            EditField::AllowWhenLocked => EditField::Repeat,
        }
    }
}

/// Type of action being edited
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ActionType {
    #[default]
    Spawn, // Run a command
    SpawnSh, // Run a shell command
    BuiltIn, // Niri built-in action
}

impl ActionType {
    pub fn next(&self) -> Self {
        match self {
            ActionType::Spawn => ActionType::SpawnSh,
            ActionType::SpawnSh => ActionType::BuiltIn,
            ActionType::BuiltIn => ActionType::Spawn,
        }
    }

    pub fn prev(&self) -> Self {
        self.next().next()
    }

    pub fn label(&self) -> &'static str {
        match self {
            ActionType::Spawn => "Run Command",
            ActionType::SpawnSh => "Shell Command",
            ActionType::BuiltIn => "Built-in Action",
        }
    }
}

/// Where a listed binding comes from
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BindingSource {
    /// Position in the config's binds block
    Config(usize),
    /// Position among the added, unsaved bindings
    Added(usize),
}

/// State for editing a keybinding
#[derive(Debug, Clone)]
pub struct EditMode {
    /// The binding being edited, or `None` for a new one
    pub target: Option<BindingSource>,
    original: Option<Keybinding>,
    pub focused_field: EditField,
    pub key_combo: TextInput,
    pub action_type: ActionType,
    pub action_value: TextInput,
    pub repeat: Option<bool>,
    pub allow_when_locked: Option<bool>,
}

impl EditMode {
    /// Create edit mode from an existing keybinding
    pub fn from_binding(source: BindingSource, binding: &Keybinding) -> Self {
        Self {
            target: Some(source),
            original: Some(binding.clone()),
            focused_field: EditField::KeyCombo,
            key_combo: TextInput::new(&*binding.combo),
            action_type: binding.action.action_type(),
            action_value: TextInput::new(binding.action.input_text()),
            repeat: binding.properties.repeat,
            allow_when_locked: binding.properties.allow_when_locked,
        }
    }

    /// Create edit mode for a new keybinding
    pub fn new_binding() -> Self {
        Self {
            target: None,
            original: None,
            focused_field: EditField::KeyCombo,
            key_combo: TextInput::default(),
            action_type: ActionType::Spawn,
            action_value: TextInput::default(),
            repeat: None,
            allow_when_locked: None,
        }
    }

    /// The focused field, if it takes text
    pub fn focused_input(&mut self) -> Option<&mut TextInput> {
        match self.focused_field {
            EditField::KeyCombo => Some(&mut self.key_combo),
            EditField::ActionValue => Some(&mut self.action_value),
            _ => None,
        }
    }

    /// Change the focused field, if it is a choice rather than text
    pub fn cycle_choice(&mut self, forward: bool) {
        match self.focused_field {
            EditField::ActionType if forward => self.action_type = self.action_type.next(),
            EditField::ActionType => self.action_type = self.action_type.prev(),
            EditField::Repeat => {
                self.repeat = match self.repeat {
                    None => Some(false),       // Default (true) -> explicit false
                    Some(false) => Some(true), // Explicit false -> explicit true
                    Some(true) => None,        // Explicit true -> default
                };
            }
            EditField::AllowWhenLocked => {
                self.allow_when_locked = match self.allow_when_locked {
                    None => Some(true),
                    Some(true) => Some(false),
                    Some(false) => None,
                };
            }
            EditField::KeyCombo | EditField::ActionValue => {}
        }
    }

    /// Convert edit state to a Keybinding
    pub fn to_keybinding(&self) -> Result<Keybinding, String> {
        let text = self.action_value.text();
        // An action the user did not touch is kept as it is, whatever it contains.
        let untouched = self.original.as_ref().filter(|o| {
            o.action.action_type() == self.action_type && o.action.input_text() == text
        });
        let binding = Keybinding {
            combo: self.key_combo.text().trim().to_string(),
            properties: BindingProperties {
                repeat: self.repeat,
                cooldown_ms: self.original.as_ref().and_then(|o| o.properties.cooldown_ms),
                allow_when_locked: self.allow_when_locked,
            },
            action: match untouched {
                Some(original) => original.action.clone(),
                None => BindingAction::parse_input(self.action_type, text)?,
            },
        };
        binding.validate()?;
        Ok(binding)
    }
}

/// Status of a binding in the effective list
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BindingStatus {
    Unchanged,
    Modified,
    Added,
}

/// A binding with its effective state for display
#[derive(Debug, Clone)]
pub struct EffectiveBinding {
    pub binding: Keybinding,
    pub source: BindingSource,
    pub status: BindingStatus,
}

/// Unsaved keybinding edits. Indices are positions in the config's binds block.
#[derive(Debug, Default, Clone)]
pub struct KeybindingChanges {
    pub modified: BTreeMap<usize, Keybinding>,
    pub deleted: BTreeSet<usize>,
    pub added: Vec<Keybinding>,
}

impl KeybindingChanges {
    pub fn is_empty(&self) -> bool {
        self.modified.is_empty() && self.deleted.is_empty() && self.added.is_empty()
    }
}

/// View model for the keybindings category
#[derive(Debug, Default)]
pub struct KeybindingsViewModel {
    /// Every entry of the config's binds block, in order
    pub bindings: Vec<Keybinding>,
    pub selected_index: usize,
    pub scroll_offset: usize,
    pub search_query: String,
    pub changes: KeybindingChanges,
    pub search_mode: bool,
    pub edit_mode: Option<EditMode>,
}

impl KeybindingsViewModel {
    /// Get effective bindings with pending changes applied
    pub fn effective_bindings(&self) -> Vec<EffectiveBinding> {
        let existing = self.bindings.iter().enumerate().filter_map(|(i, original)| {
            if self.changes.deleted.contains(&i) {
                return None;
            }
            let modified = self.changes.modified.get(&i);
            Some(EffectiveBinding {
                binding: modified.unwrap_or(original).clone(),
                source: BindingSource::Config(i),
                status: match modified {
                    Some(_) => BindingStatus::Modified,
                    None => BindingStatus::Unchanged,
                },
            })
        });
        let added = self.changes.added.iter().enumerate().map(|(i, b)| EffectiveBinding {
            binding: b.clone(),
            source: BindingSource::Added(i),
            status: BindingStatus::Added,
        });
        existing.chain(added).collect()
    }

    /// Get filtered effective bindings based on search query
    pub fn filtered_bindings(&self) -> Vec<EffectiveBinding> {
        let mut bindings = self.effective_bindings();
        if !self.search_query.is_empty() {
            bindings.retain(|eb| eb.binding.matches_search(&self.search_query));
        }
        bindings
    }

    /// Get the currently selected binding
    pub fn selected(&self) -> Option<EffectiveBinding> {
        self.filtered_bindings().into_iter().nth(self.selected_index)
    }

    pub fn start_edit(&mut self) {
        if let Some(eb) = self.selected() {
            self.edit_mode = Some(EditMode::from_binding(eb.source, &eb.binding));
        }
    }

    /// Turn the open edit dialog into a pending change. The dialog stays open on errors.
    pub fn confirm_edit(&mut self) -> Result<(), String> {
        let Some(edit) = &self.edit_mode else {
            return Ok(());
        };
        let new = edit.to_keybinding()?;
        let target = edit.target;

        let combo = normalize_combo(&new.combo);
        let clash = self
            .effective_bindings()
            .into_iter()
            .find(|eb| Some(eb.source) != target && normalize_combo(&eb.binding.combo) == combo);
        if let Some(eb) = clash {
            let action = eb.binding.action.short_description();
            return Err(format!("{} is already bound to {action}", eb.binding.combo));
        }

        let source = target.unwrap_or(BindingSource::Added(self.changes.added.len()));
        match target {
            None => self.changes.added.push(new),
            Some(BindingSource::Added(i)) => self.changes.added[i] = new,
            Some(BindingSource::Config(i)) if self.bindings[i] == new => {
                self.changes.modified.remove(&i);
            }
            Some(BindingSource::Config(i)) => {
                self.changes.modified.insert(i, new);
            }
        }
        self.edit_mode = None;

        // Keep the edited binding selected, even if it no longer matches the search.
        let find = |vm: &Self| vm.filtered_bindings().iter().position(|eb| eb.source == source);
        if find(self).is_none() {
            self.clear_search();
        }
        self.selected_index = find(self).unwrap_or(0);
        Ok(())
    }

    pub fn delete_selected(&mut self) {
        match self.selected().map(|eb| eb.source) {
            Some(BindingSource::Config(i)) => {
                self.changes.modified.remove(&i);
                self.changes.deleted.insert(i);
            }
            Some(BindingSource::Added(i)) => {
                self.changes.added.remove(i);
            }
            None => {}
        }
        self.clamp_selection();
    }

    /// Select the binding for this combo if there is one, for after the config was read again
    pub fn select_combo(&mut self, combo: Option<String>) {
        let bindings = self.filtered_bindings();
        if let Some(i) = bindings.iter().position(|eb| Some(&eb.binding.combo) == combo.as_ref()) {
            self.selected_index = i;
        }
        self.clamp_selection();
    }

    /// Keep the selection on a listed binding after the list changed
    pub fn clamp_selection(&mut self) {
        let last = self.filtered_bindings().len().saturating_sub(1);
        self.selected_index = self.selected_index.min(last);
    }

    /// Select next binding
    pub fn select_next(&mut self) {
        let count = self.filtered_bindings().len();
        if count > 0 {
            self.selected_index = (self.selected_index + 1) % count;
        }
    }

    /// Select previous binding
    pub fn select_prev(&mut self) {
        let count = self.filtered_bindings().len();
        if count > 0 {
            self.selected_index = (self.selected_index + count - 1) % count;
        }
    }

    /// Set search query and reset selection
    pub fn set_search(&mut self, query: String) {
        self.search_query = query;
        self.selected_index = 0;
        self.scroll_offset = 0;
    }

    /// Clear search
    pub fn clear_search(&mut self) {
        self.set_search(String::new());
        self.search_mode = false;
    }

    /// Check if there are pending changes
    pub fn has_pending_changes(&self) -> bool {
        !self.changes.is_empty()
    }

    /// Update scroll offset for visible area
    pub fn update_scroll(&mut self, visible_height: usize) {
        self.scroll_offset =
            super::scroll_to(self.scroll_offset, self.selected_index, visible_height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(s: &str) -> Vec<String> {
        shell_split(s).unwrap()
    }

    #[test]
    fn commands_split_like_a_shell() {
        assert_eq!(split("alacritty"), ["alacritty"]);
        assert_eq!(
            split("wpctl set-volume @DEFAULT_AUDIO_SINK@ 0.1+"),
            ["wpctl", "set-volume", "@DEFAULT_AUDIO_SINK@", "0.1+"]
        );
        assert_eq!(split("sh -c 'echo hello'"), ["sh", "-c", "echo hello"]);
        assert_eq!(split(r#"a "b \"c\" \d" '' x\ y"#), ["a", r#"b "c" \d"#, "", "x y"]);
        assert!(shell_split("a 'b").is_err());
        assert!(shell_split("a \"b").is_err());
        assert!(shell_split("a \\").is_err());
    }

    #[test]
    fn unchanged_action_text_gives_back_the_same_action() {
        let string = |s: &str| ActionArg { name: None, value: ActionValue::String(s.into()) };
        let prop = |n: &str, value| ActionArg { name: Some(n.into()), value };
        let built_in = |name: &str, args| BindingAction::BuiltIn { name: name.into(), args };
        let actions = [
            BindingAction::Spawn(
                ["sh", "-c", "it's \"a\" \\ b", "", "å", "a\nb"].map(String::from).into(),
            ),
            BindingAction::SpawnSh("  echo 'x'  | cat ".into()),
            built_in("close-window", vec![]),
            built_in("focus-workspace", vec![ActionArg { name: None, value: ActionValue::Int(2) }]),
            built_in("focus-workspace", vec![string("2")]),
            built_in("focus-workspace", vec![string("my space")]),
            built_in("focus-workspace", vec![string("a\"b\\c=d")]),
            built_in("set-column-width", vec![string("100")]),
            built_in("set-column-width", vec![string("-10%")]),
            built_in("set-window-height", vec![string("+5")]),
            built_in("quit", vec![prop("skip-confirmation", ActionValue::Bool(true))]),
            built_in("x", vec![string("true"), string("null"), string(""), string("-1")]),
            built_in("x", vec![prop("a", ActionValue::Null), prop("b", ActionValue::Float(1.0))]),
            built_in("x", vec![prop("a", ActionValue::String("b c".into()))]),
        ];
        for action in actions {
            let text = action.input_text();
            let parsed = BindingAction::parse_input(action.action_type(), &text);
            assert_eq!(parsed.as_ref(), Ok(&action), "{text}");
        }
    }

    #[test]
    fn typed_actions_get_sensible_types() {
        let parse = |s| parse_built_in(s).unwrap().input_text();
        assert_eq!(parse("focus-workspace 1"), "focus-workspace 1");
        assert_eq!(parse("set-column-width 50%"), "set-column-width 50%");
        // niri only takes this size as a string
        assert_eq!(parse("set-column-width 100"), "set-column-width \"100\"");
        assert_eq!(parse("focus-monitor 1"), "focus-monitor \"1\"");
        assert!(parse_built_in("spawn firefox").is_err());
        assert!(parse_built_in("spawn-sh ls").is_err());
        assert!(parse_built_in("focus-workspace \"a").is_err());
        assert!(parse_built_in("focus-workspace \"a\"b").is_err());
        assert!(parse_built_in("quit =true").is_err());
        assert!(parse_built_in("quit skip-confirmation=").is_err());
        assert!(parse_built_in("quit; close-window").is_err());
    }

    #[test]
    fn combos_compare_like_niri() {
        let same = |a, b| normalize_combo(a).unwrap() == normalize_combo(b).unwrap();
        assert!(same("Mod+Shift+T", "shift+MOD+t"));
        assert!(same("Win+T", "Super+T"));
        assert!(same("Mod5+Q", "ISO_Level3_Shift+Q"));
        assert!(!same("Mod+T", "Super+T"));
        assert!(!same("Q", "Mod5+Q"));
        for bad in ["", "Mod+", "Hyper+T", "Mod++"] {
            assert!(normalize_combo(bad).is_err(), "{bad}");
        }
    }
}
