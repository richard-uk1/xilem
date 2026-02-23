// Copyright 2024 the Xilem Authors
// SPDX-License-Identifier: Apache-2.0

//! Shows how to use an interactive grid layout in Masonry.

// On Windows platform, don't show a console when opening the app.
#![cfg_attr(not(test), windows_subsystem = "windows")]

use masonry::core::{ErasedAction, NewWidget, Widget as _, WidgetId};
use masonry::dpi::LogicalSize;
use masonry::layout::Length;
use masonry::theme::default_property_set;
use masonry::widgets::listgrid::{self, Position};
use masonry::widgets::{Button, Flex, Label, listgrid::ListGrid};
use masonry_winit::app::{AppDriver, DriverCtx, NewWindow, WindowId};
use masonry_winit::winit::window::Window;

struct Driver {
    window_id: WindowId,
}

impl AppDriver for Driver {
    fn on_action(
        &mut self,
        window_id: WindowId,
        _ctx: &mut DriverCtx<'_, '_>,
        _widget_id: WidgetId,
        action: ErasedAction,
    ) {
        if action.is::<listgrid::Action>() {
            let listgrid::Action::Select(index) = *action.downcast::<listgrid::Action>().unwrap();
            tracing::info!("clicked listgrid index {index:?}");
        }
        debug_assert_eq!(window_id, self.window_id, "unknown window");
    }
}

/// Creates a grid with a bunch of buttons
pub fn make_grid() -> NewWidget<ListGrid> {
    let grid_content = (0..5).flat_map(|column| {
        (0..5).filter_map(move |row| {
            if (column + row) % 7 == 0 {
                None
            } else {
                Some((
                    Position::new(column, row),
                    Label::new(format!("({column}, {row})")).with_auto_id(),
                ))
            }
        })
    });

    // Arrange widgets in a 4 by 4 grid.
    let mut grid = ListGrid::new(5, 5);
    for (position, widget) in grid_content {
        grid.add_child(position, widget);
    }
    for (idx, width) in [100., 200.].into_iter().enumerate() {
        grid.set_column_width(idx, Some(Length::px(width)));
    }
    grid.with_auto_id()
}

fn main() {
    let driver = Driver {
        window_id: WindowId::next(),
    };
    let grid = make_grid();
    let button = Button::new(Label::new("Press Me").with_auto_id()).with_auto_id();
    let main_widget = Flex::column()
        .with_fixed(grid)
        .with_fixed(button)
        .with_auto_id();

    let window_size = LogicalSize::new(800.0, 500.0);
    let window_attributes = Window::default_attributes()
        .with_title("ListGrid")
        .with_resizable(true)
        .with_min_inner_size(window_size);

    masonry_winit::app::run(
        vec![NewWindow::new_with_id(
            driver.window_id,
            window_attributes,
            main_widget.erased(),
        )],
        driver,
        default_property_set(),
    )
    .unwrap();
}

// --- MARK: TESTS
#[cfg(test)]
mod tests {
    use masonry::theme::default_property_set;
    use masonry_testing::{TestHarness, TestHarnessParams, assert_render_snapshot};

    use super::*;

    #[test]
    fn screenshot_test() {}
}
