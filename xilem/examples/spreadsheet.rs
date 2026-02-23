//! An example of using the listgrid to implement a spreadsheet
use masonry::layout::Length;
use winit::{dpi::LogicalSize, error::EventLoopError};
use xilem::{
    EventLoop, EventLoopBuilder, WidgetView, WindowOptions, Xilem,
    style::Style,
    view::{
        CrossAxisAlignment, ListGridExt, MainAxisAlignment, Position, flex_col, label, list_grid,
    },
};

struct Spreadsheet;

fn app_logic(_state: &mut Spreadsheet) -> impl WidgetView<Spreadsheet> + use<> {
    flex_col(
        list_grid(
            [
                label("hello").list_grid_pos(Position::new(0, 0)),
                label("hello").list_grid_pos(Position::new(1, 1)),
                label("hello").list_grid_pos(Position::new(2, 1)),
                label("hello").list_grid_pos(Position::new(2, 2)),
            ],
            3,
            3,
        )
        .gap(Length::px(8.)),
    )
    .cross_axis_alignment(CrossAxisAlignment::Center)
    .main_axis_alignment(MainAxisAlignment::Center)
}

pub(crate) fn run(event_loop: EventLoopBuilder) -> Result<(), EventLoopError> {
    let data = Spreadsheet;

    let min_window_size = LogicalSize::new(200., 200.);
    let window_size = LogicalSize::new(400., 500.);
    let window_options = WindowOptions::new("Spreadsheet").with_min_inner_size(min_window_size);
    // On iOS, winit has unsensible handling of `inner_size`
    // See https://github.com/rust-windowing/winit/issues/2308 for more details
    #[cfg(not(target_os = "ios"))]
    let window_options = window_options.with_initial_inner_size(window_size);
    let app = Xilem::new_simple(data, app_logic, window_options);
    app.run_in(event_loop)?;
    Ok(())
}

// Boilerplate code: Identical across all applications which support Android

fn main() -> Result<(), EventLoopError> {
    run(EventLoop::with_user_event())
}
