//! A grid widget that supports cursor cell selection and (in future) keyboard cell selection

// Copyright 2026 the Xilem Authors
// SPDX-License-Identifier: Apache-2.0
#![allow(unused)]

use std::{any::TypeId, mem};

use accesskit::{Node, Role};
use itertools::Itertools;
use masonry_core::core::{
    CollectionWidget, CursorIcon, EventCtx, PointerButton, PointerButtonEvent, PointerEvent,
    PointerState, PropertiesMut, QueryCtx, WidgetPod,
};
use masonry_core::debug_panic;
use masonry_core::layout::{LayoutSize, LenDef, Length};
use tracing::{Span, trace_span};
use vello::Scene;
use vello::kurbo::{Affine, Line, Rect, Stroke};

use crate::core::{
    AccessCtx, ChildrenIds, HasProperty, LayoutCtx, MeasureCtx, NewWidget, PaintCtx, PropertiesRef,
    RegisterCtx, UpdateCtx, Widget, WidgetId, WidgetMut,
};
use crate::kurbo::{Axis, Point, Size};
use crate::layout::{LenReq, SizeDef};
use crate::properties::Gap;
use crate::widgets::listgrid::layout::MaxLengthCache;

mod cell;
use cell::Cell;

mod action;
pub use action::Action;

mod axis;
pub use axis::AxisSpec;

mod index;
pub use index::Position;

mod layout;
use layout::{AxisLayout, Layout};

/// A widget that has a 2D grid of cells.
///
/// The main differences between this and the `Grid` widget are:
///  1. No merged cells (for now)
///  2. No missing cells
///  3. Cells participate in tab navigation
///  4. Cells have click events similar to buttons, and they support keyboard navigation
pub struct ListGrid {
    row_specs: Vec<AxisSpec>,
    column_specs: Vec<AxisSpec>,
    /// Cells of the listgrid
    ///
    /// Cells are in row-major order and contain their computed rect area to draw in
    children: Vec<Cell>,

    // TODO it should be possible to navigate using keyboard to a particular cell
    active: Option<Position>,

    layout: Layout,
    max_length_cache: MaxLengthCache,
}

// --- MARK: BUILDERS
impl ListGrid {
    /// Create a ListGrid with empty cells.
    pub fn new(mut column_count: usize, mut row_count: usize) -> Self {
        if row_count == 0 {
            debug_panic!("row_count should be > 0");
            row_count = 1;
        }
        if column_count == 0 {
            debug_panic!("column_count should be > 0");
            column_count = 1;
        }
        Self {
            children: vec![],
            row_specs: vec![AxisSpec::default(); row_count],
            column_specs: vec![AxisSpec::default(); column_count],
            active: None,
            layout: Layout::new(row_count, column_count),
            max_length_cache: MaxLengthCache::new(row_count, column_count),
        }
    }

    /// Create a new `ListGrid`
    ///
    /// # Panics
    ///
    /// Will panic if `column_count` or `row_count` is 0 and debug assertions are enabled.
    pub fn from_cells(
        cells: impl IntoIterator<Item = NewWidget<impl Widget + ?Sized>>,
        mut column_count: usize,
        mut row_count: usize,
    ) -> Self {
        let mut this = Self::new(column_count, row_count);
        let mut cells = cells.into_iter().fuse();
        let mut index = Position::ZERO;
        for _ in 0..(this.row_count() * this.column_count()) {
            let Some(cell) = cells.next() else {
                break;
            };
            this.children.push(Cell::new(cell, index));
            index.advance(column_count, 1);
        }
        this
    }

    /// Add a cell
    pub fn with_cell(mut self, index: Position, cell: NewWidget<impl Widget + ?Sized>) -> Self {
        self.add_child(index, cell);
        self
    }

    /// Add a cell
    pub fn add_child(
        &mut self,
        position: Position,
        child: NewWidget<impl Widget + ?Sized>,
    ) -> &mut Self {
        self.children.push(Cell::new(child, position));
        self
    }

    /// Set all rows to the given height
    pub fn with_uniform_row_height(mut self, height: Length) -> Self {
        for row in self.row_specs.iter_mut() {
            row.length = Some(height);
        }
        self.clear_cache();
        self
    }

    /// Set a row to the given height.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not in bounds and debug assertions are enabled.
    pub fn with_row_height(mut self, index: usize, height: Option<Length>) -> Self {
        self.set_row_height(index, height);
        self
    }

    /// Set all columns to the given width
    pub fn with_uniform_column_width(mut self, width: Length) -> Self {
        for column in self.column_specs.iter_mut() {
            column.length = Some(width);
        }
        self.clear_cache();
        self
    }

    /// Set a column to the given width.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not in bounds and debug assertions are enabled.
    pub fn with_column_width(mut self, index: usize, width: Option<Length>) -> Self {
        self.set_column_width(index, width);
        self
    }
}

// --- MARK: METHODS

impl ListGrid {
    /// Get the current number of rows
    fn row_count(&self) -> usize {
        self.row_specs.len()
    }

    fn set_row_count_inner(&mut self, mut new_row_count: usize) {
        if new_row_count == 0 {
            debug_panic!("row_count should be > 0");
            new_row_count = 1;
        }

        // Remove cells that are now out of range.
        self.children
            .retain(|cell| cell.position.row < new_row_count);

        if let Some(active) = &mut self.active {
            active.row = active.row.min(new_row_count - 1);
        }

        self.layout.set_dirty_layout();
        self.max_length_cache
            .update_row_column_count(new_row_count, self.column_count());

        self.row_specs.resize(new_row_count, AxisSpec::default());
    }

    fn set_column_count_inner(&mut self, mut new_column_count: usize) {
        if new_column_count == 0 {
            debug_panic!("column_count should be > 0");
            new_column_count = 1;
        }

        self.children
            .retain(|cell| cell.position.column < new_column_count);

        if let Some(active) = &mut self.active {
            active.column = active.column.min(new_column_count - 1);
        }

        self.layout.set_dirty_layout();
        self.max_length_cache
            .update_row_column_count(self.row_count(), new_column_count);

        self.column_specs
            .resize(new_column_count, AxisSpec::default());
    }

    /// Get the current number of columns
    pub fn column_count(&self) -> usize {
        self.column_specs.len()
    }

    /// Set a column to the given width.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not in bounds and debug assertions are enabled.
    pub fn set_column_width(&mut self, index: usize, width: Option<Length>) -> &mut Self {
        let Some(column) = self.column_specs.get_mut(index) else {
            debug_panic!(
                "index {index} out of bounds ({} columns)",
                self.column_specs.len()
            );
            return self;
        };
        column.length = width;
        self.clear_cache();
        self
    }

    /// Set a row to the given height.
    ///
    /// # Panics
    ///
    /// Panics if `index` is not in bounds and debug assertions are enabled.
    pub fn set_row_height(&mut self, index: usize, height: Option<Length>) -> &mut Self {
        let Some(row) = self.row_specs.get_mut(index) else {
            debug_panic!(
                "index {index} out of bounds ({} rows)",
                self.row_specs.len()
            );
            return self;
        };
        row.length = height;
        self.clear_cache();
        self
    }

    /// Insert a cell, replacing anything already present
    pub fn set_cell(
        &mut self,
        offset: usize,
        index: Position,
        cell: NewWidget<impl Widget + ?Sized>,
    ) -> &mut Self {
        let col_count = self.column_count();
        self.children[offset] = Cell::new(cell, index);
        self
    }

    /// Compute and cache the width and height of each row and column
    fn compute_cell_dimensions(&mut self, scale: f64, size: Size, gap_dp: f64) {
        self.layout.layout_cells(
            scale,
            gap_dp,
            &self.row_specs,
            &self.column_specs,
            &self.max_length_cache,
        );
    }

    // not sure if this is actually needed
    fn clear_cache(&mut self) {
        self.layout.set_dirty_layout();
        self.max_length_cache.set_dirty_max_lengths();
    }
}

// --- MARK: WIDGETMUT
impl ListGrid {
    /// Increase or decrease the number of rows to match the new count
    pub fn set_row_count(this: &mut WidgetMut<'_, Self>, new_row_count: usize) {
        this.widget.set_row_count_inner(new_row_count);
        this.ctx.children_changed();
    }

    /// Increase or decrease the number of rows to match the new count
    pub fn set_column_count(this: &mut WidgetMut<'_, Self>, new_row_count: usize) {
        this.widget.set_column_count_inner(new_row_count);
        this.ctx.children_changed();
    }
}

// --- MARK: COLLECTIONWIDGET
impl CollectionWidget<Position> for ListGrid {
    /// Returns the number of children.
    fn len(&self) -> usize {
        self.children.len()
    }

    /// Returns `true` if there are no children.
    fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    /// Returns a mutable reference to the child widget at the given index.
    ///
    /// # Panics
    ///
    /// Panics if `idx` is out of bounds.
    fn get_mut<'t>(this: &'t mut WidgetMut<'_, Self>, idx: usize) -> WidgetMut<'t, dyn Widget> {
        let child = &mut this.widget.children[idx].widget;
        this.ctx.get_mut(child)
    }

    /// Appends a child widget to the collection.
    fn add(
        this: &mut WidgetMut<'_, Self>,
        child: NewWidget<impl Widget + ?Sized>,
        index: impl Into<Position>,
    ) {
        let child = Cell::new(child, index.into());
        this.widget.children.push(child);
        this.ctx.children_changed();
    }

    /// Inserts a child widget at the given index.
    ///
    /// # Panics
    ///
    /// Panics if `idx` is larger than the number of children.
    fn insert(
        this: &mut WidgetMut<'_, Self>,
        idx: usize,
        child: NewWidget<impl Widget + ?Sized>,
        position: impl Into<Position>,
    ) {
        let child = Cell::new(child, position.into());
        this.widget.children.insert(idx, child);
        this.ctx.children_changed();
    }

    /// Replaces the child widget at the given index.
    ///
    /// # Panics
    ///
    /// Panics if `idx` is out of bounds.
    fn set(
        this: &mut WidgetMut<'_, Self>,
        idx: usize,
        child: NewWidget<impl Widget + ?Sized>,
        position: impl Into<Position>,
    ) {
        let child = Cell::new(child, position.into());
        let old_child = std::mem::replace(&mut this.widget.children[idx], child);
        this.ctx.remove_child(old_child.widget);
    }

    /// Sets the child params at the given index.
    ///
    /// # Panics
    ///
    /// Panics if `idx` is out of bounds.
    fn set_params(this: &mut WidgetMut<'_, Self>, idx: usize, params: impl Into<Position>) {
        let child = &mut this.widget.children[idx];
        child.update_position(params.into());
        this.ctx.request_layout();
    }

    /// Swaps the index of two children.
    ///
    /// This also swaps the [`GridParams`] `x` and `y` with the other child.
    ///
    /// # Panics
    ///
    /// Panics if `a` or `b` are out of bounds.
    fn swap(this: &mut WidgetMut<'_, Self>, a: usize, b: usize) {
        let a_pos = this.widget.children[a].position;
        let b_pos = this.widget.children[b].position;

        this.widget.children.swap(a, b);

        this.widget.children[a].position = a_pos;
        this.widget.children[b].position = b_pos;

        this.ctx.children_changed();
    }

    /// Removes the child at the given index.
    ///
    /// # Panics
    ///
    /// Panics if `idx` is out of bounds.
    fn remove(this: &mut WidgetMut<'_, Self>, idx: usize) {
        let child = this.widget.children.remove(idx);
        this.ctx.remove_child(child.widget);
    }

    /// Removes all children.
    fn clear(this: &mut WidgetMut<'_, Self>) {
        for child in this.widget.children.drain(..) {
            this.ctx.remove_child(child.widget);
        }
    }
}

impl HasProperty<Gap> for ListGrid {}

// --- MARK: IMPL WIDGET
impl Widget for ListGrid {
    type Action = Action;

    fn accepts_pointer_interaction(&self) -> bool {
        true
    }

    fn on_pointer_event(
        &mut self,
        ctx: &mut EventCtx<'_>,
        props: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        match event {
            PointerEvent::Down(PointerButtonEvent {
                button: Some(PointerButton::Primary),
                state: PointerState { position, .. },
                ..
            }) => {
                let position = ctx.local_position(*position);
                let Some(index) = self.layout.find_index(position) else {
                    // cursor not over grid
                    return;
                };
                ctx.submit_action::<Action>(Action::Select(index));
            }
            _ => (),
        }
    }

    fn accepts_focus(&self) -> bool {
        // TODO
        //true
        false
    }

    fn accepts_text_input(&self) -> bool {
        // TODO
        //true
        false
    }

    fn register_children(&mut self, ctx: &mut RegisterCtx<'_>) {
        for child in self.children.iter_mut() {
            ctx.register_child(&mut child.widget);
        }
    }

    fn property_changed(&mut self, ctx: &mut UpdateCtx<'_>, property_type: TypeId) {
        Gap::prop_changed(ctx, property_type);
    }

    fn measure(
        &mut self,
        ctx: &mut MeasureCtx<'_>,
        props: &PropertiesRef<'_>,
        axis: Axis,
        mut len_req: LenReq,
        cross_length: Option<f64>,
    ) -> f64 {
        // TODO: Remove HACK: Until scale factor rework happens, just pretend it's always 1.0.
        //       https://github.com/linebender/xilem/issues/1264
        let scale = 1.0;

        let gap = props.get::<Gap>();
        let gap_length = gap.gap.dp(scale);

        self.max_length_cache
            .compute_max_lengths(ctx, len_req, self.children.iter_mut());

        let axis_specs = match axis {
            Axis::Horizontal => &self.column_specs,
            Axis::Vertical => &self.row_specs,
        };
        // n-1 gaps between n cells
        self.max_length_cache
            .calculate_total_length(scale, axis, axis_specs)
            + gap_length * axis_specs.len().saturating_sub(1) as f64
    }

    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, props: &PropertiesRef<'_>, size: Size) {
        // TODO: Remove HACK: Until scale factor rework happens, just pretend it's always 1.0.
        //       https://github.com/linebender/xilem/issues/1264
        let scale = 1.0;

        let gap = props.get::<Gap>();
        let gap_dp = gap.gap.dp(scale);

        self.max_length_cache.compute_max_lengths_layout(
            ctx,
            LenReq::MaxContent,
            self.children.iter_mut(),
        );
        self.compute_cell_dimensions(scale, size, gap_dp);

        for child in self.children.iter_mut() {
            let area = self.layout.rect(child.position);
            let auto_size = SizeDef::fixed(area.size());

            let child_size = ctx.compute_size(&mut child.widget, auto_size, area.size().into());
            ctx.run_layout(&mut child.widget, child_size);

            ctx.place_child(&mut child.widget, dbg!(area.origin()));
        }
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_>, _props: &PropertiesRef<'_>, scene: &mut Scene) {
        // paint the baseline if we're debugging layout
        if ctx.debug_paint_enabled() {
            let color = ctx.debug_color();
            let border_box = ctx.border_box();
            let content_box = ctx.content_box();
            let baseline = content_box.height() - ctx.first_baseline();
            let line = Line::new((border_box.x0, baseline), (border_box.x1, baseline));

            let stroke_style = Stroke::new(1.0).with_dashes(0., [4.0, 4.0]);
            scene.stroke(&stroke_style, Affine::IDENTITY, color, None, &line);
        }
    }

    fn accessibility_role(&self) -> Role {
        Role::Grid
    }

    fn accessibility(
        &mut self,
        _ctx: &mut AccessCtx<'_>,
        _props: &PropertiesRef<'_>,
        _node: &mut Node,
    ) {
    }

    fn children_ids(&self) -> ChildrenIds {
        self.children
            .iter()
            .map(|child| child.widget.id())
            .collect()
    }

    fn get_cursor(&self, ctx: &QueryCtx<'_>, pos: Point) -> CursorIcon {
        CursorIcon::Pointer
    }

    fn make_trace_span(&self, id: WidgetId) -> Span {
        trace_span!("ListGrid", id = id.trace())
    }
}

/// Iterate over cells with their 2D indices
///
/// This is a free function because it would violate borrowing if on ListGrid
fn indexed_cells(
    column_count: usize,
    cells: &mut [Cell],
) -> impl Iterator<Item = (Position, &mut Cell)> {
    cells
        .iter_mut()
        .enumerate()
        .map(move |(idx, cell)| (Position::from_row_major(column_count, idx), cell))
}

// --- MARK: TESTS
#[cfg(test)]
mod tests {}
