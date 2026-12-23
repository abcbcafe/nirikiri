use anyhow::{Context, Result};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::Frame;
use std::collections::HashMap;

use crate::category::Category;
use crate::config::{
    configured_position, edit_appearance, edit_keybindings, edit_output_positions,
    parse_appearance, parse_keybindings, Checked, ConfigDocument, ConfigLocation, SaveError,
    Validator,
};
use crate::ipc::Compositor;
use crate::message::Message;
use crate::model::{
    AppearanceEditor, AppearanceListItem, AppearanceViewModel, ColorEditField, EditMode,
    KeybindingChanges, KeybindingsViewModel, OutputViewModel, Position, SnapSide,
    TextInput,
};
use crate::view::{
    AppearanceDetailWidget, AppearanceEditWidget, AppearanceListWidget, KeybindingDetailWidget,
    KeybindingEditWidget, KeybindingsListWidget, NoticeWidget, OutputInfoWidget, OutputListWidget,
    PopupWidget, StatusBarWidget, TabBarWidget,
};
use crate::widgets::{CanvasViewport, MonitorCanvasWidget};

/// Below this size nothing useful fits, and only quitting works.
const MIN_WIDTH: u16 = 40;
const MIN_HEIGHT: u16 = 12;

const INCLUDE_NOTICE: &str = "Included files are not read here, and may override what you save";

/// Feedback in the status bar about the last thing the user did
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Info(String),
    Error(String),
}

/// Something that would lose unsaved changes, waiting for the user to agree
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pending {
    Quit,
    Reload,
    Discard(Category),
}

/// A message that needs dismissing
struct Popup {
    title: String,
    text: String,
    scroll: usize,
}

/// Main application state
pub struct App {
    category: Category,
    outputs: OutputViewModel,
    keybindings: KeybindingsViewModel,
    appearance: AppearanceViewModel,
    viewport: CanvasViewport,

    location: ConfigLocation,
    config: Result<ConfigDocument, String>,
    validator: Validator,
    niri: Box<dyn Compositor>,
    /// Why the outputs are unknown
    niri_error: Option<String>,
    /// While outputs may be at unsaved positions: where they were before that
    preview: Option<HashMap<String, Position>>,

    status: Option<Status>,
    confirm: Option<Pending>,
    popup: Option<Popup>,
    too_small: bool,
    pub should_quit: bool,
}

impl App {
    pub fn new(location: ConfigLocation, validator: Validator, niri: Box<dyn Compositor>) -> Self {
        let mut app = Self {
            category: Category::default(),
            outputs: OutputViewModel::default(),
            keybindings: KeybindingsViewModel::default(),
            appearance: AppearanceViewModel::default(),
            viewport: CanvasViewport::default(),
            location,
            config: Err(String::new()),
            validator,
            niri,
            niri_error: None,
            preview: None,
            status: None,
            confirm: None,
            popup: None,
            too_small: false,
            should_quit: false,
        };
        app.reload();
        app
    }

    /// Read everything again, dropping unsaved changes.
    fn reload(&mut self) {
        let restored = self.stop_preview();
        let selected = self.keybindings.selected().map(|eb| eb.binding.combo);
        self.outputs.pending_changes.clear();
        self.keybindings.changes = KeybindingChanges::default();
        self.appearance.changes.clear();

        match self.niri.outputs() {
            Ok(mut outputs) => {
                // niri may still report the previewed positions for a moment
                for output in &mut outputs {
                    if let Some(position) = restored.get(&output.name) {
                        output.position = *position;
                    }
                }
                self.outputs.set_outputs(outputs);
                self.niri_error = None;
            }
            Err(e) => {
                self.outputs.set_outputs(Vec::new());
                self.niri_error = Some(format!("{e:#}"));
            }
        }
        self.config = ConfigDocument::load(&self.location).map_err(|e| format!("{e:#}"));
        self.read_config(selected);
    }

    /// Show what the config now says, keeping unsaved changes and selecting the given binding.
    fn read_config(&mut self, selected: Option<String>) {
        if let Ok(config) = &self.config {
            self.keybindings.bindings = parse_keybindings(config);
            self.appearance.settings = parse_appearance(config);
        } else {
            self.keybindings.bindings.clear();
            self.appearance.settings = Default::default();
        }
        self.keybindings.select_combo(selected);
    }

    fn has_changes(&self, category: Category) -> bool {
        match category {
            Category::Outputs => self.outputs.has_pending_changes(),
            Category::Keybindings => {
                self.keybindings.has_pending_changes() || self.keybindings.edit_mode.is_some()
            }
            Category::Appearance => {
                self.appearance.has_pending_changes() || self.appearance.edit_mode.is_some()
            }
        }
    }

    fn unsaved(&self) -> Vec<Category> {
        Category::all().iter().copied().filter(|c| self.has_changes(*c)).collect()
    }

    /// Do something right away, or ask first if it would lose unsaved changes.
    fn request(&mut self, action: Pending) {
        let loses_changes = match action {
            Pending::Quit | Pending::Reload => !self.unsaved().is_empty(),
            Pending::Discard(category) => self.has_changes(category),
        };
        if loses_changes {
            self.confirm = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: Pending) {
        self.status = None;
        match action {
            Pending::Quit => self.should_quit = true,
            Pending::Reload => {
                self.reload();
                if self.config.is_ok() && self.status.is_none() {
                    self.status = Some(Status::Info("Reloaded".into()));
                }
            }
            Pending::Discard(Category::Outputs) => {
                self.outputs.pending_changes.clear();
                self.stop_preview();
            }
            Pending::Discard(Category::Appearance) => self.appearance.changes.clear(),
            Pending::Discard(Category::Keybindings) => {
                self.keybindings.changes = KeybindingChanges::default();
                self.keybindings.clamp_selection();
            }
        }
    }

    /// Process a message and update state
    fn update(&mut self, message: Message) {
        match message {
            Message::Quit => self.request(Pending::Quit),
            Message::SwitchCategory(category) => self.category = category,
            Message::SelectNext => match self.category {
                Category::Outputs => self.outputs.select_next(),
                Category::Keybindings => self.keybindings.select_next(),
                Category::Appearance => self.appearance.select_next(),
            },
            Message::SelectPrev => match self.category {
                Category::Outputs => self.outputs.select_prev(),
                Category::Keybindings => self.keybindings.select_prev(),
                Category::Appearance => self.appearance.select_prev(),
            },
            Message::StartEdit => match self.category {
                Category::Outputs => {}
                Category::Keybindings => self.keybindings.start_edit(),
                Category::Appearance => self.appearance.start_edit(),
            },
            Message::Save => self.save(),
            Message::Reload => self.request(Pending::Reload),
            Message::DiscardChanges => self.request(Pending::Discard(self.category)),

            Message::MoveOutput { dx, dy } => self.outputs.move_selected(dx, dy),
            Message::Snap(side) => self.outputs.snap_selected(side),
            Message::Normalize => self.outputs.normalize(),
            Message::ZoomIn => self.viewport.zoom_in(),
            Message::ZoomOut => self.viewport.zoom_out(),
            Message::ResetView => self.viewport.reset(),
            Message::PreviewChanges => self.preview(),

            Message::StartSearch => self.keybindings.search_mode = true,
            Message::ClearSearch => self.keybindings.clear_search(),
            Message::AddKeybinding => self.keybindings.edit_mode = Some(EditMode::new_binding()),
            Message::DeleteKeybinding => self.keybindings.delete_selected(),

            Message::ToggleSection => self.appearance.toggle_selected_section(),
            Message::CycleValue { forward } => self.appearance.cycle_selected(forward),
            Message::AdjustValue(amount) => self.appearance.adjust_selected(amount),
        }
    }

    fn save(&mut self) {
        if !self.has_changes(self.category) {
            let undone = self.category == Category::Outputs && self.preview.is_some();
            if undone {
                self.stop_preview();
            }
            let text = if undone { "Nothing to save; preview undone" } else { "Nothing to save in this tab" };
            self.status.get_or_insert(Status::Info(text.into()));
            return;
        }
        self.status = Some(match self.try_save() {
            Ok(status) => status,
            Err(e) => {
                let message = e.to_string();
                if let SaveError::Rejected(why) = e {
                    let text = format!(
                        "Your config file was not changed. Esc closes this, j/k scrolls.\n\n{why}"
                    );
                    let title = " niri rejects this config - not saved ".to_string();
                    self.popup = Some(Popup { title, text, scroll: 0 });
                }
                Status::Error(message)
            }
        });
    }

    fn try_save(&mut self) -> Result<Status, SaveError> {
        let config = self.config.as_mut().map_err(|e| anyhow::anyhow!("{e}"))?;
        let text = match self.category {
            Category::Outputs => {
                check_overlap(&self.outputs)?;
                // Save every position, not only changed ones: niri places outputs without one
                // automatically, which could undo what is shown here.
                let positions: Vec<_> = self.outputs.layout().collect();
                edit_output_positions(config, &positions)?
            }
            Category::Keybindings => edit_keybindings(config, &self.keybindings.changes)?,
            Category::Appearance => {
                let changes: Vec<_> =
                    self.appearance.changes.iter().map(|(f, v)| (*f, v.clone())).collect();
                edit_appearance(config, &changes)?
            }
        };

        let checked = config.save(text, self.validator)?;
        let selected = self.keybindings.selected().map(|eb| eb.binding.combo);

        match self.category {
            Category::Outputs => {
                for output in &mut self.outputs.outputs {
                    if let Some(position) = self.outputs.pending_changes.remove(&output.name) {
                        output.position = position;
                    }
                }
            }
            Category::Keybindings => self.keybindings.changes = KeybindingChanges::default(),
            Category::Appearance => self.appearance.changes.clear(),
        }
        self.read_config(selected);

        // Tell niri to reload its config so the changes take effect right away.
        let reloaded = self.niri.reload_config();
        if self.category == Category::Outputs {
            // niri keeps previewed positions if the config's outputs did not change.
            self.stop_preview();
        }
        Ok(match (reloaded, checked) {
            (Err(e), _) => Status::Error(format!("Saved, but not applied: {e:#}")),
            (Ok(()), Checked::ByNiri) => Status::Info("Saved".into()),
            (Ok(()), Checked::No) => {
                Status::Info("Saved without checking: no niri command found".into())
            }
        })
    }

    fn preview(&mut self) {
        if !self.outputs.has_pending_changes() {
            let text = if self.preview.is_some() { "Preview undone" } else { "Nothing to preview" };
            self.stop_preview();
            self.status.get_or_insert(Status::Info(text.into()));
            return;
        }
        let result = check_overlap(&self.outputs).and_then(|()| {
            let live = self.outputs.outputs.iter().filter(|o| o.enabled);
            self.preview
                .get_or_insert_with(|| live.map(|o| (o.name.clone(), o.position)).collect());
            let layout: Vec<_> =
                self.outputs.layout().map(|(o, pos)| (o.name.clone(), pos)).collect();
            layout.iter().try_for_each(|(name, pos)| self.niri.set_position(name, Some(*pos)))
        });
        self.status = Some(match result {
            Ok(()) => Status::Info("Previewing: s saves, Esc goes back".into()),
            Err(e) => {
                self.stop_preview();
                Status::Error(format!("Preview failed: {e:#}"))
            }
        });
    }

    /// Undo a preview, if there is one. Returns where the outputs should now be.
    pub fn stop_preview(&mut self) -> HashMap<String, Position> {
        let Some(mut positions) = self.preview.take() else {
            return HashMap::new();
        };
        // The config may have changed since we read it, and niri follows the file.
        let config = ConfigDocument::load(&self.location).ok();

        for output in &self.outputs.outputs {
            let Some(before) = positions.get_mut(&output.name) else {
                continue;
            };
            let position = match &config {
                Some(config) => match configured_position(config, output) {
                    Some(position) => {
                        *before = position;
                        Some(position)
                    }
                    // Not in an included file either, so niri placed it automatically
                    None if !config.has_includes() => None,
                    None => Some(*before),
                },
                None => Some(*before),
            };
            if let Err(e) = self.niri.set_position(&output.name, position) {
                self.status = Some(Status::Error(format!("Could not undo the preview: {e:#}")));
            }
        }
        positions
    }

    /// Handle a terminal event. Returns whether the screen needs redrawing.
    pub fn handle_event(&mut self, event: Event) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.handle_key(key),
            Event::Paste(text) => self.handle_paste(&text),
            Event::Resize(..) => {}
            _ => return false,
        }
        true
    }

    fn handle_key(&mut self, key: KeyEvent) {
        let ctrl_c = key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL;

        if let Some(action) = self.confirm {
            match key.code {
                // Pressing Ctrl+C again insists
                _ if ctrl_c => {
                    self.confirm = None;
                    self.perform(Pending::Quit);
                }
                KeyCode::Char('y' | 'Y') => {
                    self.confirm = None;
                    self.perform(action);
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => self.confirm = None,
                _ => {}
            }
            return;
        }
        if ctrl_c || (self.too_small && key.code == KeyCode::Char('q')) {
            self.popup = None;
            return self.request(Pending::Quit);
        }
        if self.too_small {
            return;
        }
        if let Some(popup) = &mut self.popup {
            match key.code {
                KeyCode::Char('j') | KeyCode::Down => popup.scroll += 1,
                KeyCode::Char('k') | KeyCode::Up => popup.scroll = popup.scroll.saturating_sub(1),
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.popup = None,
                _ => {}
            }
            return;
        }

        self.status = None;

        let searching = self.category == Category::Keybindings
            && self.keybindings.search_mode
            && self.config.is_ok();

        // Ctrl and Alt combinations mean nothing here, except that AltGr arrives as Ctrl+Alt on
        // some terminals, which has to work for typing.
        let ctrl_alt = KeyModifiers::CONTROL | KeyModifiers::ALT;
        let mods = key.modifiers & ctrl_alt;
        let typing = searching
            || self.keybindings.edit_mode.is_some()
            || self.appearance.edit_mode.is_some();
        let types_character = typing && mods == ctrl_alt;
        if !mods.is_empty() && !types_character {
            return;
        }

        if self.category == Category::Keybindings && self.keybindings.edit_mode.is_some() {
            self.handle_keybinding_dialog(key.code);
        } else if self.category == Category::Appearance && self.appearance.edit_mode.is_some() {
            self.handle_appearance_dialog(key.code);
        } else if let Some(category) = Category::from_function_key(key.code) {
            self.update(Message::SwitchCategory(category));
        } else if searching {
            self.handle_search(key.code);
        } else if let Some(message) = self.message_for(key.code) {
            self.update(message);
        }
    }

    fn message_for(&self, code: KeyCode) -> Option<Message> {
        // Without a config there is nothing to edit
        let usable = self.config.is_ok();
        let common = match code {
            KeyCode::Char('q') => Some(Message::Quit),
            KeyCode::Char('r') => Some(Message::Reload),
            KeyCode::Char('s') if usable => Some(Message::Save),
            _ => None,
        };
        common.or_else(|| match self.category {
            Category::Outputs => outputs_message(code),
            _ if !usable => None,
            Category::Keybindings => self.keybindings_message(code),
            Category::Appearance => self.appearance_message(code),
        })
    }

    fn keybindings_message(&self, code: KeyCode) -> Option<Message> {
        Some(match code {
            KeyCode::Char('j') | KeyCode::Down => Message::SelectNext,
            KeyCode::Char('k') | KeyCode::Up => Message::SelectPrev,
            KeyCode::Char('/') => Message::StartSearch,
            KeyCode::Esc if !self.keybindings.search_query.is_empty() => Message::ClearSearch,
            KeyCode::Enter => Message::StartEdit,
            KeyCode::Char('a') => Message::AddKeybinding,
            KeyCode::Char('d') => Message::DeleteKeybinding,
            KeyCode::Esc => Message::DiscardChanges,
            _ => return None,
        })
    }

    fn appearance_message(&self, code: KeyCode) -> Option<Message> {
        let on_header =
            matches!(self.appearance.selected_item(), Some(AppearanceListItem::SectionHeader(_)));
        Some(match code {
            KeyCode::Char('j') | KeyCode::Down => Message::SelectNext,
            KeyCode::Char('k') | KeyCode::Up => Message::SelectPrev,
            KeyCode::Tab => Message::ToggleSection,
            KeyCode::Char(' ') if on_header => Message::ToggleSection,
            KeyCode::Char(' ') | KeyCode::Right => Message::CycleValue { forward: true },
            KeyCode::Left => Message::CycleValue { forward: false },
            KeyCode::Enter => Message::StartEdit,
            KeyCode::Char('+' | '=') => Message::AdjustValue(1.0),
            KeyCode::Char('-') => Message::AdjustValue(-1.0),
            KeyCode::Esc => Message::DiscardChanges,
            _ => return None,
        })
    }

    fn handle_search(&mut self, code: KeyCode) {
        let mut query = self.keybindings.search_query.clone();
        match code {
            KeyCode::Esc => self.keybindings.clear_search(),
            KeyCode::Enter => self.keybindings.search_mode = false,
            KeyCode::Down => self.keybindings.select_next(),
            KeyCode::Up => self.keybindings.select_prev(),
            KeyCode::Backspace => {
                query.pop();
                self.keybindings.set_search(query);
            }
            KeyCode::Char(c) => {
                query.push(c);
                self.keybindings.set_search(query);
            }
            _ => {}
        }
    }

    fn handle_keybinding_dialog(&mut self, code: KeyCode) {
        let Some(edit) = &mut self.keybindings.edit_mode else {
            return;
        };
        match code {
            KeyCode::Esc => self.keybindings.edit_mode = None,
            KeyCode::Enter => {
                if let Err(e) = self.keybindings.confirm_edit() {
                    self.status = Some(Status::Error(e));
                }
            }
            KeyCode::Tab | KeyCode::Down => edit.focused_field = edit.focused_field.next(),
            KeyCode::BackTab | KeyCode::Up => edit.focused_field = edit.focused_field.prev(),
            _ => match edit.focused_input() {
                Some(input) => edit_text(input, code),
                None => match code {
                    KeyCode::Char(' ') | KeyCode::Right => edit.cycle_choice(true),
                    KeyCode::Left => edit.cycle_choice(false),
                    _ => {}
                },
            },
        }
    }

    fn handle_appearance_dialog(&mut self, code: KeyCode) {
        let Some(edit) = &mut self.appearance.edit_mode else {
            return;
        };
        match (code, &mut edit.editor) {
            (KeyCode::Esc, _) => self.appearance.edit_mode = None,
            (KeyCode::Enter, _) => {
                if let Err(e) = self.appearance.confirm_edit() {
                    self.status = Some(Status::Error(e));
                }
            }
            (KeyCode::Tab | KeyCode::Down, AppearanceEditor::Color(c)) => c.focus_next(true),
            (KeyCode::BackTab | KeyCode::Up, AppearanceEditor::Color(c)) => c.focus_next(false),
            (KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right, AppearanceEditor::Color(c))
                if matches!(
                    c.focused_field,
                    ColorEditField::ColorType | ColorEditField::GradientRelativeTo
                ) =>
            {
                c.cycle_choice();
            }
            _ => {
                if let Some(input) = edit.focused_input() {
                    edit_text(input, code);
                }
            }
        }
    }

    /// Pasted text only ever goes into a text field; it never triggers commands.
    fn handle_paste(&mut self, text: &str) {
        if self.confirm.is_some() || self.popup.is_some() || self.too_small {
            return;
        }
        match self.category {
            Category::Keybindings if self.keybindings.edit_mode.is_some() => {
                let edit = self.keybindings.edit_mode.as_mut();
                if let Some(input) = edit.and_then(|e| e.focused_input()) {
                    input.paste(text);
                }
            }
            Category::Keybindings if self.keybindings.search_mode => {
                let mut query = TextInput::new(&*self.keybindings.search_query);
                query.paste(text);
                self.keybindings.set_search(query.text().to_string());
            }
            Category::Appearance => {
                let edit = self.appearance.edit_mode.as_mut();
                if let Some(input) = edit.and_then(|e| e.focused_input()) {
                    input.paste(text);
                }
            }
            _ => {}
        }
    }

    /// Render the UI
    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        self.too_small = area.width < MIN_WIDTH || area.height < MIN_HEIGHT;
        if self.too_small {
            let text = match self.confirm {
                Some(_) => "Unsaved changes. Lose them? [y/n]".to_string(),
                None => format!("Terminal too small (needs {MIN_WIDTH}x{MIN_HEIGHT})"),
            };
            frame.render_widget(NoticeWidget::plain(&text), area);
            return;
        }

        let unsaved = self.unsaved();
        let notice = self.notice();
        let status = StatusBarWidget {
            keybinds: self.category.keybinds(),
            status: self.status.as_ref(),
            notice: notice.as_deref(),
            has_changes: unsaved.contains(&self.category),
        };
        let [tabs, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(status.height(area.width)),
        ])
        .areas(area);

        frame.render_widget(
            TabBarWidget {
                current: self.category,
                unsaved: &unsaved,
                path: &self.location.write.display().to_string(),
            },
            tabs,
        );
        frame.render_widget(status, footer);

        match (self.category, &self.config) {
            (Category::Outputs, _) => self.draw_outputs(frame, body),
            (_, Err(e)) => {
                let text = format!("{e}\n\nFix the file, then press r to reload it.");
                frame.render_widget(NoticeWidget::error(" Could not load the config ", &text), body);
            }
            (Category::Keybindings, _) => self.draw_keybindings(frame, body, area),
            (Category::Appearance, _) => self.draw_appearance(frame, body, area),
        }

        if let Some(action) = self.confirm {
            let names: Vec<_> = match action {
                Pending::Discard(category) => vec![category.name()],
                _ => unsaved.iter().map(|c| c.name()).collect(),
            };
            let question = match action {
                Pending::Quit => "Quit without saving?",
                Pending::Reload => "Reload and lose them?",
                Pending::Discard(_) => "Discard them?",
            };
            let text = format!("Unsaved changes in {}.\n{question}\n\n[y] Yes   [n] No", names.join(", "));
            frame.render_widget(PopupWidget::new(" Unsaved changes ", &text), area);
        } else if let Some(Popup { title, text, scroll }) = &mut self.popup {
            let popup = PopupWidget::new(title, text);
            *scroll = (*scroll).min(popup.max_scroll(area));
            frame.render_widget(popup.scrolled(*scroll), area);
        }
    }

    /// Something worth knowing about the current tab regardless of the last key press
    fn notice(&self) -> Option<String> {
        if self.category == Category::Outputs {
            if let Some((a, b)) = self.outputs.overlap() {
                return Some(format!("{a} and {b} overlap; niri would ignore these positions"));
            }
        }
        match &self.config {
            Err(e) if self.category == Category::Outputs => Some(format!("Config not loaded: {e}")),
            Ok(config) if config.has_includes() => Some(INCLUDE_NOTICE.to_string()),
            _ => None,
        }
    }

    fn draw_outputs(&self, frame: &mut Frame, area: Rect) {
        if let Some(e) = &self.niri_error {
            let text = format!(
                "{e}\n\nMonitors can only be arranged while niri is running. \
                 The other tabs still work."
            );
            frame.render_widget(NoticeWidget::error(" Outputs unavailable ", &text), area);
            return;
        }

        // Left panel (list + info) and right panel (canvas)
        let [left, right] =
            Layout::horizontal([Constraint::Length(25), Constraint::Min(10)]).areas(area);
        let [list, info] =
            Layout::vertical([Constraint::Min(4), Constraint::Max(9)]).areas(left);

        frame.render_widget(OutputListWidget::new(&self.outputs, true), list);
        frame.render_widget(OutputInfoWidget::new(&self.outputs), info);
        frame.render_widget(MonitorCanvasWidget::new(&self.outputs, &self.viewport, true), right);
    }

    fn draw_keybindings(&mut self, frame: &mut Frame, area: Rect, screen: Rect) {
        self.keybindings.update_scroll(area.height.saturating_sub(2) as usize);
        let [list, detail] = body_columns(area);

        frame.render_widget(KeybindingsListWidget::new(&self.keybindings, true), list);
        frame.render_widget(KeybindingDetailWidget::new(self.keybindings.selected()), detail);

        if let Some(edit) = &self.keybindings.edit_mode {
            frame.render_widget(KeybindingEditWidget::new(edit, self.error()), screen);
        }
    }

    fn draw_appearance(&mut self, frame: &mut Frame, area: Rect, screen: Rect) {
        self.appearance.update_scroll(area.height.saturating_sub(2) as usize);
        let [list, detail] = body_columns(area);

        frame.render_widget(AppearanceListWidget::new(&self.appearance, true), list);
        frame.render_widget(AppearanceDetailWidget::new(&self.appearance), detail);

        if let Some(edit) = &self.appearance.edit_mode {
            frame.render_widget(AppearanceEditWidget::new(edit, self.error()), screen);
        }
    }

    fn error(&self) -> Option<&str> {
        match &self.status {
            Some(Status::Error(e)) => Some(e),
            _ => None,
        }
    }
}

fn body_columns(area: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(area)
}

fn check_overlap(outputs: &OutputViewModel) -> Result<()> {
    match outputs.overlap() {
        Some((a, b)) => Err(anyhow::anyhow!("{a} and {b} overlap")).context("move them apart first"),
        None => Ok(()),
    }
}

fn outputs_message(code: KeyCode) -> Option<Message> {
    Some(match code {
        KeyCode::Tab => Message::SelectNext,
        KeyCode::BackTab => Message::SelectPrev,
        KeyCode::Char('H') => Message::Snap(SnapSide::Left),
        KeyCode::Char('L') => Message::Snap(SnapSide::Right),
        KeyCode::Char('K') => Message::Snap(SnapSide::Above),
        KeyCode::Char('J') => Message::Snap(SnapSide::Below),
        KeyCode::Char('h') => Message::MoveOutput { dx: -10, dy: 0 },
        KeyCode::Char('j') => Message::MoveOutput { dx: 0, dy: 10 },
        KeyCode::Char('k') => Message::MoveOutput { dx: 0, dy: -10 },
        KeyCode::Char('l') => Message::MoveOutput { dx: 10, dy: 0 },
        KeyCode::Char('+' | '=') => Message::ZoomIn,
        KeyCode::Char('-') => Message::ZoomOut,
        KeyCode::Char('0') => Message::ResetView,
        KeyCode::Char('n') => Message::Normalize,
        KeyCode::Char('p') => Message::PreviewChanges,
        KeyCode::Esc => Message::DiscardChanges,
        _ => return None,
    })
}

fn edit_text(input: &mut TextInput, code: KeyCode) {
    match code {
        KeyCode::Char(c) => input.insert(c),
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete(),
        KeyCode::Left => input.left(),
        KeyCode::Right => input.right(),
        KeyCode::Home => input.home(),
        KeyCode::End => input.end(),
        _ => {}
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
