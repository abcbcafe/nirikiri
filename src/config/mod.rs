pub mod appearance;
pub mod document;
mod edit;
pub mod keybindings;
pub mod outputs;
#[cfg(test)]
pub mod testing;

pub use appearance::{edit_appearance, parse_appearance};
pub use document::{
    validate_with_niri, Checked, ConfigDocument, ConfigLocation, SaveError, Validator,
};
pub use keybindings::{edit_keybindings, parse_keybindings};
pub use outputs::{configured_position, edit_output_positions};
