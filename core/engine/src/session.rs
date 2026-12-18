//! Pure reader/navigation state.
//!
//! The session knows nothing about rendering or UI; shells read its state and
//! ask the engine to rasterize the pages the session reports as visible.

use pustaka_contract::{
    PageIndex, ReaderAction, ReaderState, ViewMode, Viewport, ZoomMode,
    DEFAULT_SPREAD_BREAKPOINT_PX,
};

/// Reader state machine for one open document.
#[derive(Debug, Clone)]
pub struct ReaderSession {
    page_count: u32,
    current_page: PageIndex,
    view_mode: ViewMode,
    zoom: ZoomMode,
    rotation: u16,
    viewport: Viewport,
    spread_breakpoint_px: f32,
}

impl ReaderSession {
    pub fn new(page_count: u32, viewport: Viewport) -> Self {
        Self {
            page_count,
            current_page: 0,
            view_mode: ViewMode::SpreadAuto,
            zoom: ZoomMode::FitPage,
            rotation: 0,
            viewport,
            spread_breakpoint_px: DEFAULT_SPREAD_BREAKPOINT_PX,
        }
    }

    pub fn with_view_mode(mut self, view_mode: ViewMode) -> Self {
        self.view_mode = view_mode;
        self
    }

    pub fn with_zoom(mut self, zoom: ZoomMode) -> Self {
        self.zoom = zoom;
        self
    }

    pub fn page_count(&self) -> u32 {
        self.page_count
    }

    pub fn current_page(&self) -> PageIndex {
        self.current_page
    }

    /// Compute the observable state.
    pub fn state(&self) -> ReaderState {
        let spread = self.is_spread();
        let visible_pages = self.visible_pages();
        ReaderState {
            current_page: self.current_page,
            page_count: self.page_count,
            view_mode: self.view_mode,
            spread,
            visible_pages,
            zoom: self.zoom,
            rotation: self.rotation,
            can_next: self.can_next(),
            can_prev: self.can_prev(),
        }
    }

    /// Apply an action and return the new state.
    pub fn dispatch(&mut self, action: ReaderAction) -> ReaderState {
        match action {
            ReaderAction::NextPage => self.next_page(),
            ReaderAction::PrevPage => self.prev_page(),
            ReaderAction::GoToPage(page_index) => self.go_to_page(page_index),
            ReaderAction::SetViewMode(mode) => {
                self.view_mode = mode;
                self.clamp_page();
            }
            ReaderAction::SetZoom(zoom) => self.zoom = zoom,
            ReaderAction::SetRotation(rotation) => self.rotation = rotation % 360,
            ReaderAction::SetViewport(viewport) => {
                self.viewport = viewport;
                self.clamp_page();
            }
        }
        self.state()
    }

    fn next_page(&mut self) {
        let step = self.page_step();
        let next = self.current_page.saturating_add(step);
        self.current_page = next.min(self.last_page());
    }

    fn prev_page(&mut self) {
        let step = self.page_step();
        self.current_page = self.current_page.saturating_sub(step);
    }

    fn go_to_page(&mut self, page_index: PageIndex) {
        self.current_page = page_index.min(self.last_page());
    }

    fn clamp_page(&mut self) {
        self.current_page = self.current_page.min(self.last_page());
    }

    fn last_page(&self) -> PageIndex {
        self.page_count.saturating_sub(1)
    }

    fn page_step(&self) -> u32 {
        if self.is_spread() {
            2
        } else {
            1
        }
    }

    fn is_spread(&self) -> bool {
        match self.view_mode {
            ViewMode::Single => false,
            ViewMode::SpreadDouble => self.page_count > 1,
            ViewMode::SpreadAuto => {
                self.page_count > 1 && self.viewport.width_px >= self.spread_breakpoint_px
            }
        }
    }

    fn visible_pages(&self) -> Vec<PageIndex> {
        if self.page_count == 0 {
            return Vec::new();
        }

        let first = self.current_page;
        if !self.is_spread() {
            return vec![first];
        }

        if first + 1 < self.page_count {
            vec![first, first + 1]
        } else {
            vec![first]
        }
    }

    fn can_next(&self) -> bool {
        if self.page_count == 0 {
            return false;
        }
        let step = self.page_step();
        self.current_page.saturating_add(step) < self.page_count
    }

    fn can_prev(&self) -> bool {
        self.current_page > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pages: u32, width: f32) -> ReaderSession {
        ReaderSession::new(
            pages,
            Viewport {
                width_px: width,
                height_px: 800.0,
            },
        )
    }

    #[test]
    fn auto_mode_is_spread_on_wide_viewport() {
        let state = session(10, 1200.0).state();
        assert!(state.spread);
        assert_eq!(state.visible_pages, vec![0, 1]);
    }

    #[test]
    fn auto_mode_is_single_on_narrow_viewport() {
        let state = session(10, 700.0).state();
        assert!(!state.spread);
        assert_eq!(state.visible_pages, vec![0]);
    }

    #[test]
    fn next_page_advances_by_spread() {
        let mut s = session(10, 1200.0);
        let state = s.dispatch(ReaderAction::NextPage);
        assert_eq!(state.current_page, 2);
        assert_eq!(state.visible_pages, vec![2, 3]);
    }

    #[test]
    fn next_page_clamps_at_end() {
        let mut s = session(5, 1200.0);
        s.dispatch(ReaderAction::GoToPage(4));
        let state = s.dispatch(ReaderAction::NextPage);
        assert_eq!(state.current_page, 4);
        assert!(!state.can_next);
        assert_eq!(state.visible_pages, vec![4]);
    }

    #[test]
    fn prev_page_does_not_underflow() {
        let mut s = session(5, 700.0);
        let state = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(state.current_page, 0);
        assert!(!state.can_prev);
    }

    #[test]
    fn goto_clamps_to_last_page() {
        let mut s = session(5, 700.0);
        let state = s.dispatch(ReaderAction::GoToPage(99));
        assert_eq!(state.current_page, 4);
    }

    #[test]
    fn empty_document_has_no_visible_pages() {
        let state = session(0, 1200.0).state();
        assert_eq!(state.visible_pages, Vec::<PageIndex>::new());
        assert!(!state.can_next);
        assert!(!state.can_prev);
    }
}
