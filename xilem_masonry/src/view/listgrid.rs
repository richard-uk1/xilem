// Copyright 2024 the Xilem Authors
// SPDX-License-Identifier: Apache-2.0

use std::marker::PhantomData;

use masonry::core::{CollectionWidget, FromDynWidget, Widget, WidgetMut};
use masonry::widgets;
use xilem_core::{ViewId, ViewPathTracker};

use crate::core::{
    AppendVec, ElementSplice, MessageCtx, MessageResult, Mut, SuperElement, View, ViewElement,
    ViewMarker, ViewSequence,
};
use crate::{Pod, ViewCtx, WidgetView};

pub use masonry::widgets::listgrid::Position;

const LISTGRID_CONTENT_VIEW_ID: ViewId = ViewId::new(0xf0c114fe);

/// A Grid layout divides a window into regions and defines the relationship
/// between inner elements in terms of size and position.
///
/// # Example
/// TODO
pub fn list_grid<State: 'static, Action, Seq: ListGridSequence<State, Action>>(
    sequence: Seq,
    col_count: usize,
    row_count: usize,
) -> ListGrid<Seq, State, Action> {
    ListGrid {
        sequence,
        col_count,
        row_count,
        phantom: PhantomData,
    }
}

/// The [`View`] created by [`grid`] from a sequence.
///
/// See `grid` documentation for more context.
#[must_use = "View values do nothing unless provided to Xilem."]
pub struct ListGrid<Seq, State, Action = ()> {
    sequence: Seq,
    col_count: usize,
    row_count: usize,

    /// Used to associate the State and Action in the call to `.grid()` with the State and Action
    /// used in the View implementation, to allow inference to flow backwards, allowing State and
    /// Action to be inferred properly
    phantom: PhantomData<fn() -> (State, Action)>,
}

mod hidden {
    use super::ListGridElement;
    use crate::core::AppendVec;

    #[doc(hidden)]
    #[expect(
        unnameable_types,
        reason = "Implementation detail, public because of trait visibility rules"
    )]
    pub struct GridState<SeqState> {
        pub(crate) seq_state: SeqState,
        pub(crate) scratch: AppendVec<ListGridElement>,
    }
}

use hidden::GridState;

impl<Seq, State, Action> ViewMarker for ListGrid<Seq, State, Action> {}

impl<State, Action, Seq> View<State, Action, ViewCtx> for ListGrid<Seq, State, Action>
where
    State: 'static,
    Action: 'static,
    Seq: ListGridSequence<State, Action>,
{
    type Element = Pod<widgets::listgrid::ListGrid>;

    type ViewState = GridState<Seq::SeqState>;

    fn build(&self, ctx: &mut ViewCtx, app_state: &mut State) -> (Self::Element, Self::ViewState) {
        let mut elements = AppendVec::default();
        let mut widget = widgets::listgrid::ListGrid::new(self.col_count, self.row_count);
        let seq_state = ctx.with_id(LISTGRID_CONTENT_VIEW_ID, |ctx| {
            self.sequence.seq_build(ctx, &mut elements, app_state)
        });
        for element in elements.drain() {
            widget.add_child(element.position, element.child.new_widget);
        }
        let mut pod = ctx.with_action_widget(|ctx| ctx.create_pod(widget));

        (
            pod,
            GridState {
                seq_state,
                scratch: elements,
            },
        )
    }

    fn rebuild(
        &self,
        prev: &Self,
        GridState { seq_state, scratch }: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        app_state: &mut State,
    ) {
        if prev.row_count != self.row_count {
            widgets::listgrid::ListGrid::set_row_count(&mut element, self.row_count);
        }
        if prev.col_count != self.col_count {
            widgets::listgrid::ListGrid::set_column_count(&mut element, self.col_count);
        }

        let mut splice = GridSplice::new(element, scratch);
        self.sequence
            .seq_rebuild(&prev.sequence, seq_state, ctx, &mut splice, app_state);
        debug_assert!(scratch.is_empty());
    }

    fn teardown(
        &self,
        GridState { seq_state, scratch }: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        element: Mut<'_, Self::Element>,
    ) {
        let mut splice = GridSplice::new(element, scratch);
        self.sequence.seq_teardown(seq_state, ctx, &mut splice);
        debug_assert!(scratch.is_empty());
    }

    fn message(
        &self,
        GridState { seq_state, scratch }: &mut Self::ViewState,
        message: &mut MessageCtx,
        element: Mut<'_, Self::Element>,
        app_state: &mut State,
    ) -> MessageResult<Action> {
        let mut splice = GridSplice::new(element, scratch);
        tracing::warn!("{message:?}");
        let result = self
            .sequence
            .seq_message(seq_state, message, &mut splice, app_state);
        debug_assert!(scratch.is_empty());
        result
    }
}

// Used to become a reference form for editing. It's provided to rebuild and teardown.
impl ViewElement for ListGridElement {
    type Mut<'w> = ListGridElementMut<'w>;
}

// Used to allow the item to be used as a generic item in ViewSequence.
impl SuperElement<Self, ViewCtx> for ListGridElement {
    fn upcast(_ctx: &mut ViewCtx, child: Self) -> Self {
        child
    }

    fn with_downcast_val<R>(
        mut this: Mut<'_, Self>,
        f: impl FnOnce(Mut<'_, Self>) -> R,
    ) -> (Self::Mut<'_>, R) {
        let r = {
            let parent = this.parent.reborrow_mut();
            let reborrow = ListGridElementMut {
                idx: this.idx,
                parent,
            };
            f(reborrow)
        };
        (this, r)
    }
}

impl<W: Widget + FromDynWidget + ?Sized> SuperElement<Pod<W>, ViewCtx> for ListGridElement {
    fn upcast(_: &mut ViewCtx, child: Pod<W>) -> Self {
        // Getting here means that the widget didn't use .grid_item or .grid_pos.
        // This currently places the widget in the top left cell.
        // There is not much else, beyond purposefully failing, that can be done here,
        // because there isn't enough information to determine an appropriate spot
        // for the widget.
        Self {
            child: child.erased(),
            position: Position::ZERO,
        }
    }

    fn with_downcast_val<R>(
        mut this: Mut<'_, Self>,
        f: impl FnOnce(Mut<'_, Pod<W>>) -> R,
    ) -> (Mut<'_, Self>, R) {
        let ret = {
            let mut child = widgets::listgrid::ListGrid::get_mut(&mut this.parent, this.idx);
            let downcast = child.downcast();
            f(downcast)
        };

        (this, ret)
    }
}

// Used for building and rebuilding the ViewSequence
impl ElementSplice<ListGridElement> for GridSplice<'_, '_> {
    fn with_scratch<R>(&mut self, f: impl FnOnce(&mut AppendVec<ListGridElement>) -> R) -> R {
        let ret = f(self.scratch);
        for element in self.scratch.drain() {
            widgets::listgrid::ListGrid::insert(
                &mut self.element,
                self.idx,
                element.child.new_widget,
                element.position,
            );
            self.idx += 1;
        }
        ret
    }

    fn insert(&mut self, element: ListGridElement) {
        widgets::listgrid::ListGrid::insert(
            &mut self.element,
            self.idx,
            element.child.new_widget,
            element.position,
        );
        self.idx += 1;
    }

    fn mutate<R>(&mut self, f: impl FnOnce(Mut<'_, ListGridElement>) -> R) -> R {
        let child = ListGridElementMut {
            parent: self.element.reborrow_mut(),
            idx: self.idx,
        };
        let ret = f(child);
        self.idx += 1;
        ret
    }

    fn skip(&mut self, n: usize) {
        self.idx += n;
    }

    fn index(&self) -> usize {
        self.idx
    }

    fn delete<R>(&mut self, f: impl FnOnce(Mut<'_, ListGridElement>) -> R) -> R {
        let ret = {
            let child = ListGridElementMut {
                parent: self.element.reborrow_mut(),
                idx: self.idx,
            };
            f(child)
        };
        widgets::listgrid::ListGrid::remove(&mut self.element, self.idx);
        ret
    }
}

/// `GridSequence` is what allows an input to the grid that contains all the grid elements.
pub trait ListGridSequence<State: 'static, Action = ()>:
    ViewSequence<State, Action, ViewCtx, ListGridElement>
{
}

impl<Seq, State, Action> ListGridSequence<State, Action> for Seq
where
    Seq: ViewSequence<State, Action, ViewCtx, ListGridElement>,
    State: 'static,
{
}

/// A trait which extends a [`WidgetView`] with methods to provide parameters for a grid item
pub trait ListGridExt<State: 'static, Action>: WidgetView<State, Action> {
    /// Applies a [`impl Into<GridParams>`](`GridParams`) with the specified position to this view.
    /// This allows the view to be placed as a child within a [`Grid`] [`View`].
    ///
    /// # Examples
    /// TODO
    fn list_grid_pos(self, position: Position) -> ListGridItem<Self, State, Action>
    where
        Action: 'static,
        Self: Sized,
    {
        list_grid_item(self, position)
    }
}

impl<State: 'static, Action, V: WidgetView<State, Action>> ListGridExt<State, Action> for V {}

/// A child widget within a [`Grid`] view.
pub struct ListGridElement {
    /// The child widget.
    child: Pod<dyn Widget>,
    /// The child's position
    position: Position,
}

/// A mutable reference to a [`GridElement`], used internally by Xilem traits.
pub struct ListGridElementMut<'w> {
    parent: WidgetMut<'w, widgets::listgrid::ListGrid>,
    idx: usize,
}

// Used for manipulating the ViewSequence.
struct GridSplice<'w, 's> {
    idx: usize,
    element: WidgetMut<'w, widgets::listgrid::ListGrid>,
    scratch: &'s mut AppendVec<ListGridElement>,
}

impl<'w, 's> GridSplice<'w, 's> {
    fn new(
        element: WidgetMut<'w, widgets::listgrid::ListGrid>,
        scratch: &'s mut AppendVec<ListGridElement>,
    ) -> Self {
        Self {
            idx: 0,
            element,
            scratch,
        }
    }
}

/// A `WidgetView` that can be used within a [`ListGrid`] [`View`]
pub struct ListGridItem<V, State, Action> {
    view: V,
    position: Position,
    phantom: PhantomData<fn() -> (State, Action)>,
}

/// Creates a [`ListGridItem`] from a view and [`Position`].
pub fn list_grid_item<V, State, Action>(
    view: V,
    position: impl Into<Position>,
) -> ListGridItem<V, State, Action>
where
    State: 'static,
    Action: 'static,
    V: WidgetView<State, Action>,
{
    ListGridItem {
        view,
        position: position.into(),
        phantom: PhantomData,
    }
}

impl<V, State, Action> ViewMarker for ListGridItem<V, State, Action> {}

impl<State, Action, V> View<State, Action, ViewCtx> for ListGridItem<V, State, Action>
where
    State: 'static,
    Action: 'static,
    V: WidgetView<State, Action>,
{
    type Element = ListGridElement;

    type ViewState = V::ViewState;

    fn build(&self, ctx: &mut ViewCtx, app_state: &mut State) -> (Self::Element, Self::ViewState) {
        let (pod, state) = self.view.build(ctx, app_state);
        (
            ListGridElement {
                child: pod.erased(),
                position: self.position,
            },
            state,
        )
    }

    fn rebuild(
        &self,
        prev: &Self,
        view_state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        app_state: &mut State,
    ) {
        {
            if self.position != prev.position {
                widgets::listgrid::ListGrid::set_params(
                    &mut element.parent,
                    element.idx,
                    self.position,
                );
            }
            let mut child = widgets::listgrid::ListGrid::get_mut(&mut element.parent, element.idx);
            self.view
                .rebuild(&prev.view, view_state, ctx, child.downcast(), app_state);
        }
    }

    fn teardown(
        &self,
        view_state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
    ) {
        let mut child = widgets::listgrid::ListGrid::get_mut(&mut element.parent, element.idx);
        self.view.teardown(view_state, ctx, child.downcast());
    }

    fn message(
        &self,
        view_state: &mut Self::ViewState,
        message: &mut MessageCtx,
        mut element: Mut<'_, Self::Element>,
        app_state: &mut State,
    ) -> MessageResult<Action> {
        let mut child = widgets::listgrid::ListGrid::get_mut(&mut element.parent, element.idx);
        self.view
            .message(view_state, message, child.downcast(), app_state)
    }
}
