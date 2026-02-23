use masonry_core::core::{NewWidget, Widget, WidgetPod};
use vello::kurbo::Rect;

use crate::widgets::listgrid::Position;

pub(super) struct Cell {
    /// The widget drawn in the cell
    pub widget: WidgetPod<dyn Widget>,
    pub position: Position,
}

impl Cell {
    pub(super) fn new(widget: NewWidget<impl Widget + ?Sized>, position: Position) -> Self {
        Self {
            widget: widget.erased().to_pod(),
            position,
        }
    }

    pub(super) fn update_position(&mut self, position: Position) {
        self.position = position;
    }
}
