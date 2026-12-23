pub mod appearance;
pub mod keybindings;
pub mod output;
pub mod text_input;

pub use appearance::{
    AppearanceEditMode, AppearanceEditor, AppearanceField, AppearanceListItem, AppearanceSection,
    AppearanceSettings, AppearanceViewModel, CenterFocusedColumn, ColorEditField, ColorEditState,
    ColorValue, FieldValue,
};
pub use keybindings::{
    ActionArg, ActionType, ActionValue, BindingAction, BindingProperties, BindingStatus, EditField,
    EditMode, EffectiveBinding, Keybinding, KeybindingChanges, KeybindingsViewModel,
};
#[cfg(test)]
pub use keybindings::BindingSource;
pub use output::{
    OutputMode, OutputState, OutputTransform, OutputViewModel, Position, Size, SnapSide,
};
pub use text_input::TextInput;

/// The scroll offset nearest to the current one that shows the selected row.
fn scroll_to(offset: usize, selected: usize, visible_height: usize) -> usize {
    if visible_height == 0 {
        return offset;
    }
    offset.clamp((selected + 1).saturating_sub(visible_height), selected)
}
