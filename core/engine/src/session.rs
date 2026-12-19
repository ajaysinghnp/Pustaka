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
        if !self.can_next() {
            return;
        }
        self.current_page = if self.is_spread() && self.current_page == 0 {
            // Closed front cover opens onto the first inside spread.
            1
        } else {
            self.current_page.saturating_add(self.page_step())
        };
    }

    fn prev_page(&mut self) {
        if !self.can_prev() {
            return;
        }
        if self.is_spread() && self.current_page == 1 {
            // Opening spread closes back onto the front cover.
            self.current_page = 0;
        } else {
            self.current_page = self.current_page.saturating_sub(self.page_step());
        }
    }

    fn go_to_page(&mut self, page_index: PageIndex) {
        let page = page_index.min(self.last_page());
        self.current_page = if self.is_spread() && page > 0 {
            if self.is_back_cover_page(page) || page % 2 == 1 {
                page
            } else {
                page.saturating_sub(1)
            }
        } else {
            page
        };
    }

    fn clamp_page(&mut self) {
        self.current_page = self.current_page.min(self.last_page());
        if self.is_spread() && self.current_page > 0 && !self.is_back_cover_page(self.current_page)
        {
            // Keep spread pages aligned to odd left-page indices after resize/mode changes.
            if self.current_page % 2 == 0 {
                self.current_page = self.current_page.saturating_sub(1);
            }
        }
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

    /// Last page is a single closed back cover when page count is even.
    fn is_back_cover_page(&self, page: PageIndex) -> bool {
        self.page_count > 1 && page == self.last_page() && page % 2 == 1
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
        if !self.is_spread() || first == 0 {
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
        if self.is_spread() && self.current_page == 0 {
            return self.page_count > 1;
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
    fn auto_mode_starts_closed_on_cover() {
        let state = session(10, 1200.0).state();
        assert!(state.spread);
        assert_eq!(state.visible_pages, vec![0]);
        assert!(state.can_next);
        assert!(!state.can_prev);
    }

    #[test]
    fn auto_mode_is_single_on_narrow_viewport() {
        let state = session(10, 700.0).state();
        assert!(!state.spread);
        assert_eq!(state.visible_pages, vec![0]);
        assert!(state.can_next);
    }

    #[test]
    fn next_page_opens_cover_then_spreads() {
        let mut s = session(10, 1200.0);
        let opened = s.dispatch(ReaderAction::NextPage);
        assert_eq!(opened.current_page, 1);
        assert_eq!(opened.visible_pages, vec![1, 2]);

        let next = s.dispatch(ReaderAction::NextPage);
        assert_eq!(next.current_page, 3);
        assert_eq!(next.visible_pages, vec![3, 4]);
    }

    #[test]
    fn previous_from_first_spread_closes_to_cover() {
        let mut s = session(10, 1200.0);
        s.dispatch(ReaderAction::NextPage);
        let state = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(state.current_page, 0);
        assert_eq!(state.visible_pages, vec![0]);
    }

    #[test]
    fn even_page_count_ends_on_single_back_cover() {
        let mut s = session(12, 1200.0);
        for _ in 0..5 {
            s.dispatch(ReaderAction::NextPage);
        }
        let last_spread = s.state();
        assert_eq!(last_spread.visible_pages, vec![9, 10]);
        assert!(last_spread.can_next);

        let back = s.dispatch(ReaderAction::NextPage);
        assert_eq!(back.current_page, 11);
        assert_eq!(back.visible_pages, vec![11]);
        assert!(!back.can_next);
        assert!(back.can_prev);

        let prev = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(prev.current_page, 9);
        assert_eq!(prev.visible_pages, vec![9, 10]);
    }

    #[test]
    fn two_page_document_turns_cover_to_back_cover() {
        let mut s = session(2, 1200.0);
        assert_eq!(s.state().visible_pages, vec![0]);

        let back = s.dispatch(ReaderAction::NextPage);
        assert_eq!(back.current_page, 1);
        assert_eq!(back.visible_pages, vec![1]);
        assert!(!back.can_next);

        let cover = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(cover.current_page, 0);
        assert_eq!(cover.visible_pages, vec![0]);
        assert!(!cover.can_prev);
    }

    #[test]
    fn odd_page_count_ends_on_spread_and_clamps() {
        let mut s = session(5, 1200.0);
        s.dispatch(ReaderAction::GoToPage(4));
        let state = s.dispatch(ReaderAction::NextPage);
        assert_eq!(state.current_page, 3);
        assert_eq!(state.visible_pages, vec![3, 4]);
        assert!(!state.can_next);
    }

    #[test]
    fn goto_normalizes_inside_pages_to_spread_start() {
        let mut s = session(12, 1200.0);
        assert_eq!(
            s.dispatch(ReaderAction::GoToPage(2)).visible_pages,
            vec![1, 2]
        );
        assert_eq!(
            s.dispatch(ReaderAction::GoToPage(10)).visible_pages,
            vec![9, 10]
        );
        assert_eq!(
            s.dispatch(ReaderAction::GoToPage(11)).visible_pages,
            vec![11]
        );
        assert_eq!(s.dispatch(ReaderAction::GoToPage(99)).current_page, 11);
    }

    #[test]
    fn prev_page_does_not_underflow() {
        let mut s = session(5, 700.0);
        let state = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(state.current_page, 0);
        assert!(!state.can_prev);
    }

    #[test]
    fn empty_document_has_no_visible_pages() {
        let state = session(0, 1200.0).state();
        assert_eq!(state.visible_pages, Vec::<PageIndex>::new());
        assert!(!state.can_next);
        assert!(!state.can_prev);
    }
}
