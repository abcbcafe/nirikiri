use super::*;
use crate::config::document::Validation;
use crate::config::testing::{assert_niri_accepts, TestDir};
use crate::model::{AppearanceField, OutputState, Size};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

/// Stands in for niri and records what it is told. Tests must never reach the real one.
#[derive(Default)]
struct FakeNiri {
    outputs: Vec<OutputState>,
    calls: Vec<String>,
    down: bool,
}

struct FakeClient(Rc<RefCell<FakeNiri>>);

impl Compositor for FakeClient {
    fn outputs(&mut self) -> Result<Vec<OutputState>> {
        let niri = self.0.borrow();
        anyhow::ensure!(!niri.down, "niri is down");
        Ok(niri.outputs.clone())
    }

    fn set_position(&mut self, output: &str, position: Option<Position>) -> Result<()> {
        let call = match position {
            Some(Position { x, y }) => format!("{output} {x},{y}"),
            None => format!("{output} auto"),
        };
        self.0.borrow_mut().calls.push(call);
        Ok(())
    }

    fn reload_config(&mut self) -> Result<()> {
        let mut niri = self.0.borrow_mut();
        anyhow::ensure!(!niri.down, "niri is down");
        niri.calls.push("reload".into());
        Ok(())
    }
}

fn accept(_: &Path) -> Validation {
    Validation::Valid
}

fn reject(_: &Path) -> Validation {
    Validation::Invalid("nope".into())
}

struct Fixture {
    dir: TestDir,
    niri: Rc<RefCell<FakeNiri>>,
    app: App,
}

fn output(name: &str, x: i32) -> OutputState {
    OutputState {
        name: name.into(),
        position: Position::new(x, 0),
        logical_size: Size::new(1920, 1080),
        enabled: true,
        ..OutputState::default()
    }
}

impl Fixture {
    fn new(name: &str, config: &str) -> Self {
        let dir = TestDir::new(&format!("app-{name}"));
        let path = dir.write("config.kdl", config);
        let niri = Rc::new(RefCell::new(FakeNiri {
            outputs: vec![output("DP-2", 1920), output("DP-1", 0)],
            ..FakeNiri::default()
        }));
        let client = Box::new(FakeClient(Rc::clone(&niri)));
        let app = App::new(ConfigLocation::explicit(path), accept, client);
        Self { dir, niri, app }
    }

    fn code(&mut self, code: KeyCode) -> &mut Self {
        self.app.handle_event(Event::Key(code.into()));
        self
    }

    /// Press keys: `<Enter>` style names for special ones, anything else as typed.
    fn keys(&mut self, keys: &str) -> &mut Self {
        let mut rest = keys;
        while let Some(c) = rest.chars().next() {
            let special = [
                ("<Enter>", KeyCode::Enter),
                ("<Esc>", KeyCode::Esc),
                ("<Tab>", KeyCode::Tab),
                ("<Down>", KeyCode::Down),
                ("<Left>", KeyCode::Left),
                ("<BS>", KeyCode::Backspace),
                ("<F1>", KeyCode::F(1)),
                ("<F2>", KeyCode::F(2)),
                ("<F3>", KeyCode::F(3)),
            ];
            if let Some((name, code)) = special.iter().find(|(name, _)| rest.starts_with(name)) {
                self.code(*code);
                rest = &rest[name.len()..];
            } else {
                self.code(KeyCode::Char(c));
                rest = &rest[c.len_utf8()..];
            }
        }
        self
    }

    fn ctrl_c(&mut self) {
        let key = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        self.app.handle_event(Event::Key(key));
    }

    fn select(&mut self, field: AppearanceField) -> &mut Self {
        self.keys("<F3>");
        let items = self.app.appearance.visible_items();
        let index = items.iter().position(|i| *i == AppearanceListItem::Field(field));
        self.app.appearance.selected_index = index.unwrap();
        self
    }

    fn config(&self) -> String {
        self.dir.read("config.kdl")
    }

    fn error(&self) -> &str {
        self.app.error().unwrap_or_else(|| panic!("no error, status is {:?}", self.app.status))
    }

    fn assert_saved(&self) {
        assert_eq!(self.app.status, Some(Status::Info("Saved".into())));
        assert_niri_accepts("app-saved", &self.config());
    }

    fn screen(&mut self, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| self.app.draw(f)).unwrap();
        terminal.backend().to_string()
    }
}

const BINDS: &str = "binds {
    Mod+A { spawn \"a\"; }
    Mod+B { spawn \"b\"; }
    Mod+C { spawn \"c\"; }
    Mod+D { spawn \"d\"; }
}
";

#[test]
fn editing_an_added_bind_does_not_touch_the_first_one() {
    let mut f = Fixture::new("edit-added", BINDS);
    f.keys("<F2>aMod+N<Tab><Tab>new<Enter>");
    f.keys("<Enter><Tab><Tab>2<Enter>s");
    f.assert_saved();
    let added = BINDS.replace("\"d\"; }\n", "\"d\"; }\n    Mod+N { spawn \"new2\"; }\n");
    assert_eq!(f.config(), added);
}

#[test]
fn edits_and_deletes_in_one_save_hit_the_selected_binds() {
    let mut f = Fixture::new("edit-delete", BINDS);
    // Edit C, delete A
    f.keys("<F2>jj<Enter><Tab><Tab>x<Enter>kkds");
    f.assert_saved();
    assert_eq!(f.config(), BINDS.replace("    Mod+A { spawn \"a\"; }\n", "").replace("\"c\"", "\"cx\""));

    // Edit B, then delete it
    let mut f = Fixture::new("edit-then-delete", BINDS);
    f.keys("<F2>j<Enter><Tab><Tab>x<Enter>ds");
    f.assert_saved();
    assert_eq!(f.config(), BINDS.replace("    Mod+B { spawn \"b\"; }\n", ""));
}

#[test]
fn binds_the_app_does_not_understand_do_not_shift_others() {
    let config = BINDS.replace("spawn \"a\"", "spawn");
    let mut f = Fixture::new("odd-bind", &config);
    f.keys("<F2>jjds");
    f.assert_saved();
    assert_eq!(f.config(), config.replace("    Mod+C { spawn \"c\"; }\n", ""));
}

#[test]
fn deleting_works_through_a_search() {
    let mut f = Fixture::new("search", BINDS);
    f.keys("<F2>/mod+c<Enter>d");
    assert_eq!(f.app.keybindings.selected().map(|eb| eb.binding.combo), None);
    f.keys("<Esc>s");
    f.assert_saved();
    assert_eq!(f.config(), BINDS.replace("    Mod+C { spawn \"c\"; }\n", ""));
}

#[test]
fn mistakes_are_reported_in_the_dialog() {
    let mut f = Fixture::new("mistakes", BINDS);
    for (combo, action, error) in [
        ("mod+b", "x", "Mod+B is already bound to b"),
        ("Hyper+X", "x", "Unknown modifier \"Hyper\" in the key combo"),
        ("Mod+", "x", "The key combo needs a key, e.g. Mod+T (use \"plus\" for the + key)"),
        ("Mod+X", "", "An action is required"),
        ("Mod+X", "x 'y", "The command has an unclosed quote"),
    ] {
        f.keys(&format!("<F2>a{combo}<Tab><Tab>{action}<Enter>"));
        assert_eq!(f.error(), error);
        assert!(f.screen(80, 24).contains(&error[..20]), "{}", f.screen(80, 24));
        f.keys("<Esc>");
    }
    assert!(!f.app.keybindings.has_pending_changes());
}

#[test]
fn appearance_changes_leave_everything_else_alone() {
    let config = "layout {\n    gaps 12.5 // roomy\n    border { width 2; }\n}\ninput {\n    keyboard {\n        repeat-delay 250 // fast\n        repeat-rate 40\n    }\n}\n";
    let mut f = Fixture::new("appearance", config);
    f.select(AppearanceField::Gaps).keys("+s");
    f.assert_saved();
    assert_eq!(f.config(), config.replace("12.5", "13.5"));
}

#[test]
fn struts_can_be_typed_and_cleared() {
    let mut f = Fixture::new("struts", "layout {\n    struts {\n        left 8\n    }\n}\n");
    f.select(AppearanceField::StrutsLeft).keys("<Enter>5<Enter>s");
    f.assert_saved();
    assert!(f.config().contains("left 85"));
    f.keys("<Enter><BS><BS><Enter>s");
    f.assert_saved();
    assert!(!f.config().contains("left"));
}

#[test]
fn unsaved_changes_survive_until_confirmed() {
    let mut f = Fixture::new("unsaved", BINDS);
    f.keys("<F2>d<F3>jj");
    f.keys("q");
    assert!(!f.app.should_quit);
    assert!(f.screen(80, 24).contains("Unsaved changes in Keybindings"), "{}", f.screen(80, 24));
    f.keys("n");
    f.keys("r<Esc>");
    assert!(f.app.keybindings.has_pending_changes());
    assert!(f.screen(80, 24).contains("Keybindings*"));

    f.keys("ry");
    assert!(!f.app.keybindings.has_pending_changes());
    f.keys("q");
    assert!(f.app.should_quit);

    let mut f = Fixture::new("ctrl-c", BINDS);
    f.keys("<F2>aMod+");
    f.ctrl_c();
    assert!(!f.app.should_quit);
    assert_eq!(f.app.keybindings.edit_mode.as_ref().unwrap().key_combo.text(), "Mod+");
    f.ctrl_c();
    assert!(f.app.should_quit);
}

#[test]
fn rejected_configs_are_explained_and_keep_the_changes() {
    let mut f = Fixture::new("rejected", BINDS);
    f.app.validator = reject;
    f.keys("<F2>ds");
    assert_eq!(f.error(), "Not saved: niri would reject this config");
    assert!(f.screen(80, 24).contains("nope"));
    assert_eq!(f.config(), BINDS);
    assert!(f.niri.borrow().calls.is_empty());

    // Trying again must not apply the change twice
    f.app.validator = accept;
    f.keys("<Esc>s");
    f.assert_saved();
    assert_eq!(f.config(), BINDS.replace("    Mod+A { spawn \"a\"; }\n", ""));
}

#[test]
fn outside_edits_are_not_overwritten() {
    let mut f = Fixture::new("outside", BINDS);
    f.dir.write("config.kdl", "// new\n");
    f.keys("<F2>ds");
    assert!(f.error().contains("changed outside nirikiri"));
    assert_eq!(f.config(), "// new\n");
}

#[test]
fn saving_a_moved_output_pins_the_others() {
    let mut f = Fixture::new("outputs", "prefer-no-csd // x\n");
    f.keys("<Tab>Js");
    f.assert_saved();
    assert_eq!(
        f.config(),
        "prefer-no-csd // x\n\noutput \"DP-1\" {\n    position x=0 y=0\n}\n\noutput \"DP-2\" {\n    position x=0 y=1080\n}\n"
    );
    assert_eq!(f.niri.borrow().calls, ["reload"]);
}

#[test]
fn overlapping_outputs_are_refused() {
    let mut f = Fixture::new("overlap", "");
    f.keys("<Tab>h");
    assert!(f.screen(100, 24).contains("DP-1 and DP-2 overlap"));
    f.keys("s");
    assert!(f.error().contains("overlap"));
    f.keys("p");
    assert!(f.error().contains("overlap"));
    assert_eq!(f.config(), "");
    assert!(f.niri.borrow().calls.is_empty());
}

#[test]
fn previews_are_undone() {
    let config = "output \"DP-1\" {\n    position x=0 y=0\n}\n";
    let mut f = Fixture::new("preview", config);
    let take_calls = |f: &Fixture| std::mem::take(&mut f.niri.borrow_mut().calls);

    f.keys("<Tab>Jp");
    assert_eq!(take_calls(&f), ["DP-1 0,0", "DP-2 0,1080"]);
    f.keys("<Esc>y");
    // DP-2 has no position in the config, so it goes back to automatic
    assert_eq!(take_calls(&f), ["DP-1 0,0", "DP-2 auto"]);
    assert!(!f.app.outputs.has_pending_changes());

    f.keys("Jps");
    f.assert_saved();
    assert_eq!(take_calls(&f), ["DP-1 0,0", "DP-2 0,1080", "reload", "DP-1 0,0", "DP-2 0,1080"]);

    f.app.stop_preview();
    assert!(take_calls(&f).is_empty());
}

#[test]
fn previews_go_back_to_what_was_there() {
    let position = |x| format!("output \"DP-2\" {{\n    position x={x} y=0\n}}\n");
    let last_call = |f: &Fixture| f.niri.borrow().calls.last().cloned();

    // Positions we cannot know from the config are restored as they were
    for config in ["include \"outputs.kdl\"\n", "output {\n"] {
        let mut f = Fixture::new("preview-unknown", config);
        f.keys("<Tab>Jp<Esc>y");
        assert_eq!(last_call(&f).unwrap(), "DP-2 1920,0", "{config}");
    }

    // The config changed on disk meanwhile: that wins, now and in the next save
    let mut f = Fixture::new("preview-outside", &position(1920));
    f.keys("<Tab>Jp");
    f.dir.write("config.kdl", &position(5000));
    f.keys("ry");
    assert_eq!(last_call(&f).unwrap(), "DP-2 5000,0");
    f.keys("<Tab>hs");
    f.assert_saved();
    assert!(f.config().contains("position x=5000 y=0"), "{}", f.config());

    // Moving back by hand leaves nothing to preview or save, but must still undo
    for key in ["p", "s"] {
        let mut f = Fixture::new("preview-moved-back", &position(1920));
        f.keys("<Tab>lph").keys(key);
        assert_eq!(last_call(&f).unwrap(), "DP-2 1920,0");
        assert!(f.app.preview.is_none());
    }
}

#[test]
fn the_edited_bind_stays_selected() {
    let selected = |f: &Fixture| f.app.keybindings.selected().unwrap().binding.combo;
    let mut f = Fixture::new("selection", BINDS);
    f.keys("<F2>/mod+b<Enter>aMod+N<Tab><Tab>new<Enter>");
    assert_eq!(selected(&f), "Mod+N");
    f.keys("d");
    assert!(!f.app.keybindings.has_pending_changes());

    f.keys("kk");
    let combo = selected(&f);
    assert_ne!(combo, "Mod+A");
    f.dir.write("config.kdl", &BINDS.replace("    Mod+A { spawn \"a\"; }\n", ""));
    f.keys("r");
    assert_eq!(selected(&f), combo);
}

#[test]
fn long_rejections_can_be_scrolled() {
    fn long(_: &Path) -> Validation {
        Validation::Invalid((0..60).map(|i| format!("line {i}\n")).collect())
    }
    let mut f = Fixture::new("long", BINDS);
    f.app.validator = long;
    f.keys("<F2>ds");
    assert!(!f.screen(80, 24).contains("line 59"));
    for _ in 0..100 {
        f.keys("j");
        f.screen(80, 24);
    }
    assert!(f.screen(80, 24).contains("line 59"));
    f.keys("k");
    assert!(!f.screen(80, 24).contains("line 59"));
    f.keys("<Esc>");
    assert!(f.app.popup.is_none());
}

#[test]
fn a_broken_config_can_be_reloaded_after_searching() {
    let mut f = Fixture::new("broken-search", BINDS);
    f.keys("<F2>/mod<F1>");
    f.dir.write("config.kdl", "binds {\n");
    f.keys("r<F2>");
    f.dir.write("config.kdl", BINDS);
    f.keys("r");
    assert!(f.app.config.is_ok());
}

#[test]
fn config_tabs_work_without_niri() {
    let mut f = Fixture::new("down", BINDS);
    f.niri.borrow_mut().down = true;
    f.keys("r");
    assert!(f.screen(80, 24).contains("Outputs unavailable"));
    f.keys("<F2>ds");
    assert_eq!(f.error(), "Saved, but not applied: niri is down");
    assert!(!f.config().contains("Mod+A"));
}

#[test]
fn broken_configs_are_not_shown_as_defaults() {
    let mut f = Fixture::new("broken", "binds {\n");
    for tab in ["<F2>", "<F3>"] {
        f.keys(tab);
        let screen = f.screen(80, 24);
        assert!(screen.contains("Could not load the config"), "{screen}");
        assert!(!screen.contains("gaps"), "{screen}");
        f.keys("adsj <Enter>");
    }
    f.dir.write("config.kdl", BINDS);
    f.keys("r<F2>");
    assert!(f.screen(80, 24).contains("Mod+A"));
    assert_eq!(f.app.error(), None);
}

#[test]
fn pasted_text_never_runs_commands() {
    let mut f = Fixture::new("paste", BINDS);
    f.keys("<F2>");
    f.app.handle_event(Event::Paste("ds\nq".into()));
    assert!(!f.app.keybindings.has_pending_changes());
    f.keys("aMod+N<Tab><Tab>");
    f.app.handle_event(Event::Paste("notify-send hi\nsd\n".into()));
    assert_eq!(f.app.keybindings.edit_mode.as_ref().unwrap().action_value.text(), "notify-send hi sd");
}

#[test]
fn key_releases_and_modified_keys_are_ignored() {
    let mut f = Fixture::new("modifiers", BINDS);
    f.keys("<F2>");
    let mut release = KeyEvent::from(KeyCode::Char('d'));
    release.kind = KeyEventKind::Release;
    assert!(!f.app.handle_event(Event::Key(release)));
    let ctrl_alt = KeyModifiers::CONTROL | KeyModifiers::ALT;
    for modifiers in [KeyModifiers::CONTROL, KeyModifiers::ALT, ctrl_alt] {
        f.app.handle_event(Event::Key(KeyEvent::new(KeyCode::Char('d'), modifiers)));
    }
    assert!(!f.app.keybindings.has_pending_changes());
    f.keys("a");
    f.app.handle_event(Event::Key(KeyEvent::new(KeyCode::Char('@'), ctrl_alt)));
    assert_eq!(f.app.keybindings.edit_mode.as_ref().unwrap().key_combo.text(), "@");
}

#[test]
fn includes_are_pointed_out() {
    let mut f = Fixture::new("includes", "include \"other.kdl\"\n");
    for tab in ["<F1>", "<F2>", "<F3>"] {
        f.keys(tab);
        assert!(f.screen(80, 24).contains("Included files are not read here, and may override what"));
    }
}

/// Draw every tab, dialog and prompt at many sizes, with awkward text.
#[test]
fn nothing_panics_at_any_size() {
    let config = "binds {
    Mod+Å { spawn-sh \"notify-send 'ååååååååååååååååååå 日本語日本語日本語'\"; }
    XF86AudioRaiseVolume allow-when-locked=true { spawn \"wpctl\" \"set-volume\"; }
}
layout { focus-ring { active-gradient from=\"#åb\" to=\"日本語日本語日本語日本語\"; }; }
";
    type Setup = fn(&mut Fixture);
    let states: [(&str, Setup); 9] = [
        ("outputs", |_| ()),
        ("binds", |f| { f.keys("<F2>"); }),
        ("bind dialog", |f| { f.keys("<F2><Enter><Tab><Tab>日<Left><Left>"); }),
        ("bind error", |f| { f.keys("<F2><Enter>+<Enter>"); }),
        ("search", |f| { f.keys("<F2>/日å"); }),
        ("appearance", |f| { f.select(AppearanceField::FocusRingActiveColor); }),
        ("gradient dialog", |f| { f.select(AppearanceField::FocusRingActiveColor).keys("<Enter>"); }),
        ("number dialog", |f| { f.select(AppearanceField::Gaps).keys("<Enter>x"); }),
        ("prompt", |f| { f.keys("<F2>dq"); }),
    ];
    for (name, setup) in states {
        let mut f = Fixture::new("sizes", config);
        setup(&mut f);
        for height in 1..30 {
            for width in (1..45).chain([60, 79, 80, 120, 200]) {
                let screen = f.screen(width, height);
                if width < MIN_WIDTH || height < MIN_HEIGHT {
                    assert!(f.app.too_small);
                } else if name.ends_with("dialog") {
                    assert!(screen.contains("Enter: OK") || width < 60, "{name}\n{screen}");
                }
            }
        }
    }
}

#[test]
fn help_and_save_state_fit_80_columns() {
    let mut f = Fixture::new("help", BINDS);
    f.keys("<F2>d");
    let screen = f.screen(80, 24);
    for text in ["[s]Save", "[r]Reload", "[Modified]"] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }
}
