//! The pages of the dashboard. Each is drawn from the store by `Dashboard`.
mod commands;
mod dictations;
mod help;
pub mod settings;
mod updates;
mod usage;
mod words;

use crate::window::Dashboard;
use gpui::{AnyElement, IntoElement, Window, div, prelude::*, px};
use gpui_component::scroll::ScrollableElement as _;

/// How wide a page's content grows before lines get too long to read.
const MEASURE: f32 = 780.;

impl Dashboard {
    /// The scrolling area under the header, wide enough to read and no wider.
    fn scroller(&self, id: &'static str, content: impl IntoElement, window: &Window) -> AnyElement {
        let side = if Self::is_narrow(window) { 24. } else { 36. };
        div()
            .size_full()
            .relative()
            .child(
                div()
                    .id(id)
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(side))
                    // Room for the bar that floats over the end of the page.
                    .pb(px(112.))
                    .child(div().w_full().max_w(px(MEASURE)).child(content)),
            )
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}
