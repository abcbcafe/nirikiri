use anyhow::{bail, Context, Result};
use niri_ipc::{
    socket::Socket, Action, ConfiguredPosition, Output, OutputAction, OutputConfigChanged,
    PositionToSet, Request, Response,
};

use super::Compositor;
use crate::model::{OutputMode, OutputState, OutputTransform, Position, Size};

/// Talks to the running niri, over a new connection each time so that a restart does not matter.
pub struct NiriClient;

fn request(request: Request) -> Result<Response> {
    let mut socket = Socket::connect().context("could not connect to niri; is it running?")?;
    let reply = socket.send(request).context("could not talk to niri")?;
    reply.map_err(|e| anyhow::anyhow!("niri error: {e}"))
}

impl Compositor for NiriClient {
    fn outputs(&mut self) -> Result<Vec<OutputState>> {
        match request(Request::Outputs)? {
            Response::Outputs(outputs) => Ok(outputs.into_values().map(convert_output).collect()),
            other => bail!("unexpected response: {other:?}"),
        }
    }

    fn set_position(&mut self, output: &str, position: Option<Position>) -> Result<()> {
        let position = match position {
            Some(Position { x, y }) => PositionToSet::Specific(ConfiguredPosition { x, y }),
            None => PositionToSet::Automatic,
        };
        let action = OutputAction::Position { position };
        match request(Request::Output { output: output.to_string(), action })? {
            Response::OutputConfigChanged(OutputConfigChanged::Applied) => Ok(()),
            Response::OutputConfigChanged(OutputConfigChanged::OutputWasMissing) => {
                bail!("{output} is no longer connected")
            }
            other => bail!("unexpected response: {other:?}"),
        }
    }

    fn reload_config(&mut self) -> Result<()> {
        request(Request::Action(Action::LoadConfigFile {})).map(|_| ())
    }
}

fn convert_output(output: Output) -> OutputState {
    let current_mode = output.current_mode.and_then(|i| output.modes.get(i)).map(|m| OutputMode {
        width: m.width.into(),
        height: m.height.into(),
        refresh_rate: f64::from(m.refresh_rate) / 1000.0,
    });
    let logical = output.logical.as_ref();
    let logical_size = match (logical, output.current_mode.and_then(|i| output.modes.get(i))) {
        (Some(l), Some(mode)) => placed_size(mode.width, mode.height, l.scale, l.transform),
        (Some(l), None) => Size::new(l.width, l.height),
        (None, _) => Size::default(),
    };

    OutputState {
        current_mode,
        scale: logical.map_or(1.0, |l| l.scale),
        transform: logical.map_or(OutputTransform::Normal, |l| OutputTransform::from_niri(&l.transform)),
        position: logical.map(|l| Position::new(l.x, l.y)).unwrap_or_default(),
        logical_size,
        // Outputs that are off have no place in the layout
        enabled: logical.is_some(),
        name: output.name,
        make: output.make,
        model: output.model,
        serial: output.serial,
    }
}

/// The logical size niri uses to place outputs. The size it reports over IPC is rounded down
/// instead of to the nearest pixel, so placing an output against that edge could overlap by one.
fn placed_size(width: u16, height: u16, scale: f64, transform: niri_ipc::Transform) -> Size {
    use niri_ipc::Transform;
    let scaled = |n: u16| (f64::from(n) / scale).round() as u32;
    let (width, height) = (scaled(width), scaled(height));
    match transform {
        Transform::Normal | Transform::_180 | Transform::Flipped | Transform::Flipped180 => {
            Size::new(width, height)
        }
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270 => {
            Size::new(height, width)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use niri_ipc::Transform;

    #[test]
    fn sizes_are_rounded_like_niri_places_outputs() {
        assert_eq!(placed_size(2256, 1504, 1.5, Transform::Normal), Size::new(1504, 1003));
        assert_eq!(placed_size(2560, 1440, 1.5, Transform::_90), Size::new(960, 1707));
        assert_eq!(placed_size(1920, 1080, 1.0, Transform::Flipped180), Size::new(1920, 1080));
    }
}
