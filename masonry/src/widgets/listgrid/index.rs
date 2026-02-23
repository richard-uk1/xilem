use vello::kurbo::Axis;

/// Index from a `ListGrid` to a cell.
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    // row first so ord is row-major
    /// The row part of the index.
    pub row: usize,
    /// The column part of the index.
    pub column: usize,
}

impl Position {
    /// (0, 0)
    pub const ZERO: Self = Self { column: 0, row: 0 };

    /// Create new index
    pub fn new(column: usize, row: usize) -> Self {
        Self { column, row }
    }

    /// Convert to an index into the cell vec.
    pub fn to_row_major(self, column_count: usize) -> usize {
        self.row * column_count + self.column
    }

    /// Convert from an index into the cell vec.
    pub fn from_row_major(column_count: usize, idx: usize) -> Self {
        let row = idx / column_count;
        let column = idx % column_count;
        Self { row, column }
    }

    /// Advance to the next element
    pub fn advance(&mut self, column_count: usize, advance_count: usize) {
        let new_column = self.column + advance_count;
        self.column = new_column % column_count;
        self.row += new_column / column_count;
    }
}

/// Represents a region of the listgrid.
pub struct Region {
    pub top_left: Position,
    /// Works like indexes (this points to the first row/col outside the region)
    pub bottom_right: Position,
}

#[cfg(test)]
mod tests {
    use super::Position;

    #[test]
    fn advance() {
        let mut index = Position::ZERO;
        index.advance(3, 1);
        assert_eq!(index.column, 1);
        assert_eq!(index.row, 0);
        index.advance(3, 3);
        assert_eq!(index.column, 1);
        assert_eq!(index.row, 1);
    }
}
