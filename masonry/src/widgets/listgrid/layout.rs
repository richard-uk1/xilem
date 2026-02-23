use std::ops::RangeInclusive;

use masonry_core::{
    core::{LayoutCtx, MeasureCtx, Widget, WidgetPod},
    layout::{LayoutSize, LenDef, LenReq},
};
use vello::kurbo::{Axis, Point, Rect};

use super::{AxisSpec, Cell, Position};

// --- MARK: ListGridLayout

/// caches. empty == not cached
pub(crate) struct Layout {
    rows: Vec<AxisLayout>,
    columns: Vec<AxisLayout>,
    dirty_layout: bool,
}

impl Layout {
    pub(crate) fn new(row_count: usize, column_count: usize) -> Self {
        Self {
            rows: vec![],
            columns: vec![],
            dirty_layout: true,
        }
    }

    pub(crate) fn rows(&self) -> &[AxisLayout] {
        &self.rows
    }

    pub(crate) fn columns(&self) -> &[AxisLayout] {
        &self.columns
    }

    pub(crate) fn set_dirty_layout(&mut self) {
        self.dirty_layout = true;
    }

    fn clear_layouts(&mut self) {
        self.rows.clear();
        self.columns.clear();
    }

    /// Fill the cache with the locations of the cells.
    pub(crate) fn layout_cells(
        &mut self,
        scale: f64,
        gap_dp: f64,
        row_specs: &[AxisSpec],
        column_specs: &[AxisSpec],
        max_lengths: &MaxLengthCache,
    ) {
        if !self.dirty_layout {
            // cache not invalidated - nothing to do
            return;
        }

        self.dirty_layout = false;
        self.clear_layouts();

        fn compute_axis(
            scale: f64,
            gap_dp: f64,
            lengths: &[f64],
            axis_specs: &[AxisSpec],
            output: &mut Vec<AxisLayout>,
        ) {
            let half_gap = gap_dp * 0.5;
            let mut acc = 0.;
            let mut iter = lengths.iter().zip(axis_specs).peekable();
            while let Some((max_length, spec)) = iter.next() {
                // no gap on hitbox for last element
                let gap_after = if iter.peek().is_some() { half_gap } else { 0. };
                // use fixed length or max cell length for this row/column
                let length = spec.length.map(|len| len.dp(scale)).unwrap_or(*max_length);
                output.push(AxisLayout {
                    span: acc..=(acc + length),
                    hit_span: (acc - half_gap).max(0.)..=(acc + length + gap_after),
                });
                acc = acc + length + gap_dp;
            }
        }

        compute_axis(
            scale,
            gap_dp,
            max_lengths.lengths(Axis::Horizontal),
            &column_specs,
            &mut self.columns,
        );
        compute_axis(
            scale,
            gap_dp,
            max_lengths.lengths(Axis::Vertical),
            &row_specs,
            &mut self.rows,
        );
    }

    pub(crate) fn rect(&self, pos: Position) -> Rect {
        let horiz_span = &self.columns[pos.column].span;
        let vert_span = &self.rows[pos.row].span;

        Rect::from_points(
            (*horiz_span.start(), *vert_span.start()),
            (*horiz_span.end(), *vert_span.end()),
        )
    }

    pub(crate) fn find_index(&self, point: Point) -> Option<Position> {
        let row = self.row_idx(point.y)?;
        let column = self.column_idx(point.x)?;
        Some(Position { column, row })
    }

    /// Get the index of the row at `y`, if any.
    ///
    /// When resolving with gaps, uses the mid-point of the gap as the split point
    fn row_idx(&self, y: f64) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.hit_span.contains(&y))
            .map(|(idx, _)| idx)
    }

    /// Get the index of the column at `x`, if any.
    ///
    /// When resolving with gaps, uses the mid-point of the gap as the split point
    fn column_idx(&self, x: f64) -> Option<usize> {
        self.columns
            .iter()
            .enumerate()
            .find(|(_, col)| col.hit_span.contains(&x))
            .map(|(idx, _)| idx)
    }
}

/// The computed row (in device pixels)
pub(crate) struct AxisLayout {
    /// The span in this axis for this row/column
    pub span: RangeInclusive<f64>,
    /// The span in this axis for this row/column used for hit testing (includes parts of gaps)
    pub hit_span: RangeInclusive<f64>,
}

// --- MARK: MaxLengthCache

/// The max length of each cell, used for measuring and layout
pub(crate) struct MaxLengthCache {
    row_max_height: Vec<f64>,
    column_max_width: Vec<f64>,
    /// if None, then any LenReq requires recomputing
    max_length_req: Option<LenReq>,
}

impl MaxLengthCache {
    pub(crate) fn new(row_count: usize, column_count: usize) -> Self {
        Self {
            row_max_height: vec![0.; row_count],
            column_max_width: vec![0.; column_count],
            max_length_req: None,
        }
    }

    pub(crate) fn update_row_column_count(&mut self, row_count: usize, column_count: usize) {
        self.row_max_height.resize(row_count, 0.);
        self.column_max_width.resize(column_count, 0.);
        self.set_dirty_max_lengths();
    }

    pub(crate) fn set_dirty_max_lengths(&mut self) {
        self.max_length_req = None;
    }

    /// This needs to be called whenever the contents of the listgrid change.
    fn clear_max_lengths(&mut self) {
        self.row_max_height.fill(0.);
        self.column_max_width.fill(0.);
    }

    pub(crate) fn compute_max_lengths_inner<'a, F>(
        &mut self,
        mut compute_length: F,
        len_req: LenReq,
        cells: impl Iterator<Item = &'a mut Cell>,
    ) where
        F: FnMut(&mut WidgetPod<dyn Widget>, LenDef, LayoutSize, Axis, Option<f64>) -> f64,
    {
        if matches!(self.max_length_req, Some(len_req)) {
            // no need to re-compute
            return;
        }

        self.max_length_req = Some(len_req);
        self.clear_max_lengths();

        if matches!(&len_req, LenReq::FitContent(_)) {
            todo!("FitContent isn't handled yet");
        }
        for cell in cells {
            let Position { row, column } = cell.position;
            let width = compute_length(
                &mut cell.widget,
                len_req.into(),
                LayoutSize::NONE,
                Axis::Horizontal,
                None,
            );
            self.column_max_width[column] = self.column_max_width[column].max(width);
            let height = compute_length(
                &mut cell.widget,
                len_req.into(),
                LayoutSize::NONE,
                Axis::Vertical,
                None,
            );
            self.row_max_height[row] = self.row_max_height[row].max(width);
        }
    }

    /// Update the cache of the max length of each column and row (over the cells in that column/row).
    ///
    /// Each cell is only iterated over once.
    ///
    /// TODO work out how to deduplicate this function
    pub(crate) fn compute_max_lengths_layout<'a>(
        &mut self,
        ctx: &mut LayoutCtx<'_>,
        len_req: LenReq,
        cells: impl Iterator<Item = &'a mut Cell>,
    ) {
        self.compute_max_lengths_inner(
            |child, auto_length, context_size, axis, cross_length| {
                ctx.compute_length(child, auto_length, context_size, axis, cross_length)
            },
            len_req,
            cells,
        );
    }

    /// Update the cache of the max length of each column and row (over the cells in that column/row).
    ///
    /// Each cell is only iterated over once.
    pub(crate) fn compute_max_lengths<'a>(
        &mut self,
        ctx: &mut MeasureCtx<'_>,
        len_req: LenReq,
        cells: impl Iterator<Item = &'a mut Cell>,
    ) {
        self.compute_max_lengths_inner(
            |child, auto_length, context_size, axis, cross_length| {
                ctx.compute_length(child, auto_length, context_size, axis, cross_length)
            },
            len_req,
            cells,
        );
    }

    /// Get the lengths along the given axis for the max size of elements in the row/column.
    ///
    /// Note: must have called `compute_max_lengths` before this function is called
    pub(crate) fn lengths(&self, axis: Axis) -> &[f64] {
        debug_assert!(
            self.max_length_req.is_some(),
            "must call `compute_max_lengths` before `lengths`"
        );
        match axis {
            Axis::Horizontal => &self.column_max_width,
            Axis::Vertical => &self.row_max_height,
        }
    }

    pub(crate) fn calculate_total_length(&self, scale: f64, axis: Axis, specs: &[AxisSpec]) -> f64 {
        let max_lengths = match axis {
            Axis::Horizontal => &self.column_max_width,
            Axis::Vertical => &self.row_max_height,
        };
        max_lengths
            .iter()
            .zip(specs)
            .fold(0., |acc, (max_length, spec)| {
                let length = match spec.length {
                    Some(length) => length.dp(scale),
                    None => *max_length,
                };
                acc + length
            })
    }
}
