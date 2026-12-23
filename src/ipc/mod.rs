pub mod client;

use anyhow::Result;

use crate::model::{OutputState, Position};

/// What the app needs from the running compositor. Tests use a fake one.
pub trait Compositor {
    fn outputs(&mut self) -> Result<Vec<OutputState>>;

    /// Move an output until the next config change. `None` means automatic placement.
    fn set_position(&mut self, output: &str, position: Option<Position>) -> Result<()>;

    fn reload_config(&mut self) -> Result<()>;
}

pub use client::NiriClient;
