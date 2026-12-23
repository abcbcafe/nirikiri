mod app;
mod category;
mod config;
mod ipc;
mod message;
mod model;
mod view;
mod widgets;

use anyhow::{bail, Context, Result};
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste};
use ratatui::crossterm::execute;
use ratatui::DefaultTerminal;
use std::io::stdout;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use app::App;
use config::{validate_with_niri, ConfigLocation};
use ipc::NiriClient;

const HELP: &str = "\
A TUI for configuring the niri Wayland compositor

Usage: nirikiri [OPTIONS]

Options:
  -c, --config <PATH>  Config file to edit [default: $NIRI_CONFIG, or niri's usual location]
  -h, --help           Print help
  -V, --version        Print version";

fn main() -> Result<()> {
    let Some(config_path) = parse_args(std::env::args_os().skip(1))? else {
        return Ok(());
    };
    let location = ConfigLocation::resolve(config_path)?;

    // Leave the main loop on these signals, so that the terminal is restored.
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGHUP] {
        signal_hook::flag::register(signal, Arc::clone(&stop))?;
    }

    // This also restores the terminal if the app panics.
    let mut terminal = ratatui::try_init().context("could not set up the terminal")?;
    // Without this, pasted line breaks would act as Enter. Not every terminal supports it.
    let _ = execute!(stdout(), EnableBracketedPaste);
    let restore = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableBracketedPaste);
        restore(info);
    }));

    let mut app = App::new(location, validate_with_niri, Box::new(NiriClient));
    let result = run(&mut terminal, &mut app, &stop);
    app.stop_preview();

    let _ = execute!(stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal, app: &mut App, stop: &AtomicBool) -> Result<()> {
    let mut redraw = true;

    while !app.should_quit && !stop.load(Ordering::Relaxed) {
        if redraw {
            terminal.draw(|f| app.draw(f))?;
        }
        redraw = event::poll(Duration::from_millis(100))? && app.handle_event(event::read()?);
    }
    Ok(())
}

/// Returns the config path if one was given, or `None` if there is nothing left to do.
fn parse_args(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Option<Option<PathBuf>>> {
    let mut args = args;
    let mut config = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => {
                println!("{HELP}");
                return Ok(None);
            }
            Some("-V" | "--version") => {
                println!("nirikiri {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("-c" | "--config") => {
                config = Some(args.next().context("--config needs a path")?.into());
            }
            Some(arg) if arg.starts_with("--config=") => {
                config = Some(PathBuf::from(&arg["--config=".len()..]));
            }
            _ => bail!("unknown argument {arg:?}\n\n{HELP}"),
        }
    }
    Ok(Some(config))
}
