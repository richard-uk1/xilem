use super::Position;

/// Action type for `ListGrid`.
#[derive(Debug)]
pub enum Action {
    /// A cell was selected
    Select(Position),
}
