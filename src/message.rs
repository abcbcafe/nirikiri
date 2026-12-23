use crate::category::Category;
use crate::model::SnapSide;

/// What a key press asks for, outside of dialogs and prompts
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Quit,
    SwitchCategory(Category),

    // Shared by all categories, applied to the current one
    SelectNext,
    SelectPrev,
    StartEdit,
    Save,
    Reload,
    DiscardChanges,

    // Outputs
    MoveOutput { dx: i32, dy: i32 },
    Snap(SnapSide),
    Normalize,
    ZoomIn,
    ZoomOut,
    ResetView,
    PreviewChanges,

    // Keybindings
    StartSearch,
    ClearSearch,
    AddKeybinding,
    DeleteKeybinding,

    // Appearance
    ToggleSection,
    CycleValue { forward: bool },
    AdjustValue(f64),
}
