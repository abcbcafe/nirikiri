use std::collections::HashMap;

/// Physical position in logical pixels
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

impl Position {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Size in logical pixels
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// Output mode (resolution and refresh rate)
#[derive(Debug, Clone, PartialEq)]
pub struct OutputMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64, // Hz
}

/// Transform for output rotation/flip
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OutputTransform {
    #[default]
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl OutputTransform {
    pub fn as_str(&self) -> &'static str {
        match self {
            OutputTransform::Normal => "normal",
            OutputTransform::Rotate90 => "90",
            OutputTransform::Rotate180 => "180",
            OutputTransform::Rotate270 => "270",
            OutputTransform::Flipped => "flipped",
            OutputTransform::Flipped90 => "flipped-90",
            OutputTransform::Flipped180 => "flipped-180",
            OutputTransform::Flipped270 => "flipped-270",
        }
    }

    pub fn from_niri(transform: &niri_ipc::Transform) -> Self {
        match transform {
            niri_ipc::Transform::Normal => OutputTransform::Normal,
            niri_ipc::Transform::_90 => OutputTransform::Rotate90,
            niri_ipc::Transform::_180 => OutputTransform::Rotate180,
            niri_ipc::Transform::_270 => OutputTransform::Rotate270,
            niri_ipc::Transform::Flipped => OutputTransform::Flipped,
            niri_ipc::Transform::Flipped90 => OutputTransform::Flipped90,
            niri_ipc::Transform::Flipped180 => OutputTransform::Flipped180,
            niri_ipc::Transform::Flipped270 => OutputTransform::Flipped270,
        }
    }
}

/// Complete state for a single output
#[derive(Debug, Clone, Default)]
pub struct OutputState {
    pub name: String,
    pub current_mode: Option<OutputMode>,
    pub scale: f64,
    pub transform: OutputTransform,
    pub position: Position,
    pub logical_size: Size,
    pub enabled: bool,
    pub make: String,
    pub model: String,
    pub serial: Option<String>,
}

impl OutputState {
    /// Whether an `output "..."` section with this name is about this output. Like niri, accepts
    /// the connector or "make model serial", ignoring case.
    pub fn matches_config_name(&self, name: &str) -> bool {
        let serial = self.serial.as_deref().unwrap_or("Unknown");
        let description = format!("{} {} {serial}", self.make, self.model);
        name.eq_ignore_ascii_case(&self.name)
            || (description != "Unknown Unknown Unknown" && name.eq_ignore_ascii_case(&description))
    }

    pub fn mode_string(&self) -> String {
        self.current_mode
            .as_ref()
            .map(|m| format!("{}x{}@{:.2}Hz", m.width, m.height, m.refresh_rate))
            .unwrap_or_else(|| "Unknown".to_string())
    }
}

/// Where to put the selected output relative to the others
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SnapSide {
    Left,
    Right,
    Above,
    Below,
}

/// View model for displaying outputs
#[derive(Debug, Clone, Default)]
pub struct OutputViewModel {
    /// Sorted by name, so that the order is the same every time
    pub outputs: Vec<OutputState>,
    pub selected_index: usize,
    pub pending_changes: HashMap<String, Position>,
}

impl OutputViewModel {
    /// Replace the outputs, keeping the same one selected.
    pub fn set_outputs(&mut self, mut outputs: Vec<OutputState>) {
        let selected = self.selected_output().map(|o| o.name.clone());
        outputs.sort_by(|a, b| a.name.cmp(&b.name));
        self.selected_index =
            outputs.iter().position(|o| Some(&o.name) == selected.as_ref()).unwrap_or(0);
        self.outputs = outputs;
    }

    pub fn selected_output(&self) -> Option<&OutputState> {
        self.outputs.get(self.selected_index)
    }

    /// The output's position including unsaved changes
    pub fn display_position(&self, output: &OutputState) -> Position {
        self.pending_changes.get(&output.name).copied().unwrap_or(output.position)
    }

    /// Every enabled output with its position including unsaved changes
    pub fn layout(&self) -> impl Iterator<Item = (&OutputState, Position)> {
        self.outputs.iter().filter(|o| o.enabled).map(|o| (o, self.display_position(o)))
    }

    pub fn has_pending_changes(&self) -> bool {
        !self.pending_changes.is_empty()
    }

    fn set_position(&mut self, name: String, position: Position) {
        let unchanged = self.outputs.iter().any(|o| o.name == name && o.position == position);
        if unchanged {
            self.pending_changes.remove(&name);
        } else {
            self.pending_changes.insert(name, position);
        }
    }

    /// Move the selected output. Does nothing for a disabled one, which has no position.
    pub fn move_selected(&mut self, dx: i32, dy: i32) {
        if let Some(output) = self.selected_output().filter(|o| o.enabled) {
            let pos = self.display_position(output);
            let new = Position::new(pos.x.saturating_add(dx), pos.y.saturating_add(dy));
            self.set_position(output.name.clone(), new);
        }
    }

    /// Put the selected output against the outermost other output on one side.
    pub fn snap_selected(&mut self, side: SnapSide) {
        let Some(output) = self.selected_output().filter(|o| o.enabled) else {
            return;
        };
        let others = self.layout().filter(|(o, _)| o.name != output.name);
        let edge = |(o, pos): &(&OutputState, Position)| match side {
            SnapSide::Left => -i64::from(pos.x),
            SnapSide::Right => i64::from(pos.x) + i64::from(o.logical_size.width),
            SnapSide::Above => -i64::from(pos.y),
            SnapSide::Below => i64::from(pos.y) + i64::from(o.logical_size.height),
        };
        let Some((other, pos)) = others.max_by_key(edge) else {
            return;
        };

        let (size, other) = (output.logical_size, other.logical_size);
        // Align top edges when side by side, and centers when stacked.
        let centered = pos.x + (other.width as i32 - size.width as i32) / 2;
        let new = match side {
            SnapSide::Left => Position::new(pos.x - size.width as i32, pos.y),
            SnapSide::Right => Position::new(pos.x + other.width as i32, pos.y),
            SnapSide::Above => Position::new(centered, pos.y - size.height as i32),
            SnapSide::Below => Position::new(centered, pos.y + other.height as i32),
        };
        self.set_position(output.name.clone(), new);
    }

    /// Shift all outputs so that the layout starts at (0, 0).
    pub fn normalize(&mut self) {
        let min_x = self.layout().map(|(_, pos)| pos.x).min().unwrap_or(0);
        let min_y = self.layout().map(|(_, pos)| pos.y).min().unwrap_or(0);
        let positions: Vec<_> = self
            .layout()
            .map(|(o, pos)| {
                let (x, y) = (pos.x.saturating_sub(min_x), pos.y.saturating_sub(min_y));
                (o.name.clone(), Position::new(x, y))
            })
            .collect();
        for (name, position) in positions {
            self.set_position(name, position);
        }
    }

    /// Two enabled outputs that overlap, if any. niri ignores such positions.
    pub fn overlap(&self) -> Option<(&str, &str)> {
        let outputs: Vec<_> = self.layout().collect();
        let end = |pos: i32, len: u32| i64::from(pos) + i64::from(len);
        for (i, (a, pa)) in outputs.iter().enumerate() {
            for (b, pb) in &outputs[i + 1..] {
                if i64::from(pa.x) < end(pb.x, b.logical_size.width)
                    && i64::from(pb.x) < end(pa.x, a.logical_size.width)
                    && i64::from(pa.y) < end(pb.y, b.logical_size.height)
                    && i64::from(pb.y) < end(pa.y, a.logical_size.height)
                {
                    return Some((&a.name, &b.name));
                }
            }
        }
        None
    }

    pub fn select_next(&mut self) {
        if !self.outputs.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.outputs.len();
        }
    }

    pub fn select_prev(&mut self) {
        if !self.outputs.is_empty() {
            self.selected_index =
                (self.selected_index + self.outputs.len() - 1) % self.outputs.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(name: &str, x: i32, y: i32, enabled: bool) -> OutputState {
        OutputState {
            name: name.into(),
            position: Position::new(x, y),
            logical_size: Size::new(1920, 1080),
            enabled,
            ..OutputState::default()
        }
    }

    fn view(outputs: Vec<OutputState>, selected: &str) -> OutputViewModel {
        let mut vm = OutputViewModel::default();
        vm.set_outputs(outputs);
        vm.selected_index = vm.outputs.iter().position(|o| o.name == selected).unwrap();
        vm
    }

    #[test]
    fn order_is_stable_and_selection_follows_the_output() {
        let mut vm = view(vec![output("B", 0, 0, true), output("A", 0, 0, true)], "B");
        assert_eq!(vm.outputs[0].name, "A");
        vm.set_outputs(vec![output("B", 0, 0, true), output("0", 0, 0, true), output("A", 0, 0, true)]);
        assert_eq!(vm.selected_output().unwrap().name, "B");
    }

    #[test]
    fn snapping_clears_every_other_output() {
        for (side, x, y) in [
            (SnapSide::Left, -1920, 0),
            (SnapSide::Right, 3840, 0),
            (SnapSide::Above, 0, -1080),
            (SnapSide::Below, 0, 1080),
        ] {
            let mut vm = view(
                vec![output("A", 0, 0, true), output("B", 1920, 0, true), output("C", 5000, 5000, true)],
                "C",
            );
            vm.snap_selected(side);
            assert_eq!(vm.overlap(), None, "{side:?}");
            let pos = vm.display_position(vm.selected_output().unwrap());
            match side {
                SnapSide::Left | SnapSide::Right => assert_eq!(pos, Position::new(x, y)),
                _ => assert_eq!(pos.y, y),
            }
        }
    }

    #[test]
    fn overlaps_are_found_and_touching_is_fine() {
        let mut vm = view(vec![output("A", 0, 0, true), output("B", 1920, 0, true)], "B");
        assert_eq!(vm.overlap(), None);
        vm.move_selected(-10, 0);
        assert_eq!(vm.overlap(), Some(("A", "B")));
        vm.move_selected(10, 0);
        assert!(!vm.has_pending_changes(), "moving back is not a change");
    }

    #[test]
    fn disabled_outputs_stay_put() {
        let mut vm = view(vec![output("A", 0, 0, true), output("B", 0, 0, false)], "B");
        vm.move_selected(10, 0);
        vm.snap_selected(SnapSide::Left);
        vm.normalize();
        assert!(!vm.has_pending_changes());
        assert_eq!(vm.overlap(), None);
    }
}
