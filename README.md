# Nirikiri
## It's a TUI for configuring niri.

Currently supports
- Outputs (monitor placement)
![Outputs view](assets/outputs_screenshot.png)

- Keybindings
![Keybindings view](assets/bindings_screenshot.png)

- Appearance (gaps, focus ring, borders, shadows and struts)

## Usage

Run with `cargo run` from the project directory, or install with `cargo install --path .`.

F1, F2 and F3 switch between tabs. The keys for each tab are listed at the bottom of the screen.
Nothing is written until you press `s`, which saves the current tab.

It edits `~/.config/niri/config.kdl`, or the file in `$NIRI_CONFIG` if that is set. If niri itself
was started with `--config` or `NIRI_CONFIG`, pass the same path with `nirikiri --config <PATH>`:
niri hides both from the programs it starts. The path in use is shown at the top right.

The Outputs tab needs a running niri. The other tabs only need the config file.

## What saving does

- Only the settings you changed are edited. Comments, formatting and everything else stay as they
  were.
- The new config is checked with `niri validate` first, and is not saved if niri would reject it.
  Without a `niri` command, it is saved unchecked and the status bar says so.
- If the file was changed by something else in the meantime, nothing is overwritten.
- The previous version is kept as `config.kdl.bak`, and the version from before nirikiri's first
  save as `config.kdl.nirikiri-original`.

## Limitations

- Files pulled in with `include` are not read. Their settings are neither shown nor edited.
- Only monitor positions can be changed, not modes, scale or rotation.
