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
use std::io::{stdout, IsTerminal};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::os::fd::{AsFd, OwnedFd};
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

    let stop = Arc::new(AtomicBool::new(false));
    stop_on_signals(Arc::clone(&stop))?;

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
    let tty = open_tty()?;
    let mut redraw = true;

    while !app.should_quit && !stop.load(Ordering::Relaxed) {
        if redraw {
            terminal.draw(|f| app.draw(f))?;
            redraw = false;
        }
        if !wait_for_input(&tty)? {
            break;
        }
        // Resizes do not count as input, so always look for events.
        while !app.should_quit && event::poll(Duration::ZERO)? {
            redraw |= app.handle_event(event::read()?);
        }
    }
    Ok(())
}

/// On SIGTERM and SIGHUP, leave the main loop so that previews are undone and the terminal is
/// restored. If that does not happen soon, exit anyway.
fn stop_on_signals(stop: Arc<AtomicBool>) -> Result<()> {
    use signal_hook::consts::{SIGHUP, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGTERM, SIGHUP])?;
    std::thread::spawn(move || {
        if signals.forever().next().is_some() {
            stop.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(2));
            ratatui::restore();
            std::process::exit(1);
        }
    });
    Ok(())
}

/// The terminal that key presses are read from, chosen like crossterm does.
fn open_tty() -> Result<OwnedFd> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        Ok(stdin.as_fd().try_clone_to_owned()?)
    } else {
        Ok(std::fs::File::open("/dev/tty").context("no terminal to read keys from")?.into())
    }
}

/// Wait briefly for input. Returns whether the terminal is still there: once it is closed,
/// crossterm would try to read from it forever.
fn wait_for_input(tty: &OwnedFd) -> Result<bool> {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    let timeout = Timespec { tv_sec: 0, tv_nsec: 100_000_000 };
    let mut fds = [PollFd::new(tty, PollFlags::IN)];
    match poll(&mut fds, Some(&timeout)) {
        Ok(_) => {
            let gone = PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL;
            Ok(!fds[0].revents().intersects(gone))
        }
        Err(rustix::io::Errno::INTR) => Ok(true),
        Err(e) => Err(e).context("could not wait for input"),
    }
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
