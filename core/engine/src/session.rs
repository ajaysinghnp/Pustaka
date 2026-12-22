//! Pure reader/navigation state.
//!
//! The session knows nothing about rendering or UI; shells read its state and
//! ask the engine to rasterize the pages the session reports as visible.

use pustaka_contract::{
    PageIndex, ReaderAction, ReaderState, ViewMode, Viewport, ZoomMode,
    DEFAULT_SPREAD_BREAKPOINT_PX,
};

/// Position within the book. Covers are synthetic UI shells and own no PDF
/// page; every PDF page (including the first and last) lives inside them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    FrontCover,
    Page(PageIndex),
    BackCover,
}

/// Reader state machine for one open document.
#[derive(Debug, Clone)]
pub struct ReaderSession {
    page_count: u32,
    position: Position,
    view_mode: ViewMode,
    zoom: ZoomMode,
    rotation: u16,
    /// Extra clockwise rotation per page index (0, 90, 180, 270).
    page_rotations: Vec<u16>,
    viewport: Viewport,
    spread_breakpoint_px: f32,
}

impl ReaderSession {
    pub fn new(page_count: u32, viewport: Viewport) -> Self {
        Self {
            page_count,
            position: Position::FrontCover,
            view_mode: ViewMode::SpreadAuto,
            zoom: ZoomMode::FitPage,
            rotation: 0,
            page_rotations: vec![0; page_count as usize],
            viewport,
            spread_breakpoint_px: DEFAULT_SPREAD_BREAKPOINT_PX,
        }
    }

    pub fn with_view_mode(mut self, view_mode: ViewMode) -> Self {
        self.view_mode = view_mode;
        self.clamp_position();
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
        match self.position {
            Position::FrontCover => 0,
            Position::Page(page) => page,
            Position::BackCover => self.last_page(),
        }
    }

    /// Extra clockwise rotation in degrees for one page (0 when none or out of
    /// range).
    pub fn page_rotation(&self, page_index: PageIndex) -> u16 {
        self.page_rotations
            .get(page_index as usize)
            .copied()
            .unwrap_or(0)
    }

    /// Compute the observable state.
    pub fn state(&self) -> ReaderState {
        let spread = self.is_spread();
        let visible_pages = self.visible_pages();
        let visible_page_rotations = visible_pages
            .iter()
            .map(|&page| self.page_rotation(page))
            .collect();
        ReaderState {
            current_page: self.current_page(),
            page_count: self.page_count,
            view_mode: self.view_mode,
            spread,
            at_front_cover: self.position == Position::FrontCover,
            at_back_cover: self.position == Position::BackCover,
            visible_pages,
            visible_page_rotations,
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
                self.clamp_position();
            }
            ReaderAction::SetZoom(zoom) => self.zoom = zoom,
            ReaderAction::SetRotation(rotation) => self.rotation = rotation % 360,
            ReaderAction::RotatePage {
                page_index,
                clockwise,
            } => {
                if let Some(rotation) = self.page_rotations.get_mut(page_index as usize) {
                    let delta = if clockwise { 90 } else { 270 };
                    *rotation = (*rotation + delta) % 360;
                }
            }
            ReaderAction::SetViewport(viewport) => {
                self.viewport = viewport;
                self.clamp_position();
            }
        }
        self.state()
    }

    fn next_page(&mut self) {
        if !self.can_next() {
            return;
        }
        self.position = match self.position {
            Position::FrontCover => Position::Page(0),
            Position::Page(page) => {
                let next = page.saturating_add(self.page_step());
                if next < self.page_count {
                    Position::Page(next)
                } else {
                    Position::BackCover
                }
            }
            Position::BackCover => Position::BackCover,
        };
    }

    fn prev_page(&mut self) {
        if !self.can_prev() {
            return;
        }
        self.position = match self.position {
            Position::BackCover => Position::Page(self.last_content_start()),
            Position::Page(page) => {
                if page == 0 {
                    Position::FrontCover
                } else if self.is_spread() {
                    Position::Page(page.saturating_sub(2))
                } else {
                    Position::Page(page.saturating_sub(1))
                }
            }
            Position::FrontCover => Position::FrontCover,
        };
    }

    fn go_to_page(&mut self, page_index: PageIndex) {
        if self.page_count == 0 {
            self.position = Position::FrontCover;
            return;
        }
        let page = page_index.min(self.last_page());
        let page = if self.is_spread() {
            // Spreads start on even zero-based indices: [0,1], [2,3], ...
            page - (page % 2)
        } else {
            page
        };
        self.position = Position::Page(page);
    }

    fn clamp_position(&mut self) {
        if let Position::Page(page) = self.position {
            if self.page_count == 0 {
                self.position = Position::FrontCover;
                return;
            }
            let page = page.min(self.last_page());
            let page = if self.is_spread() {
                page - (page % 2)
            } else {
                page
            };
            self.position = Position::Page(page);
        }
    }

    fn last_page(&self) -> PageIndex {
        self.page_count.saturating_sub(1)
    }

    fn last_content_start(&self) -> PageIndex {
        let last = self.last_page();
        if self.is_spread() {
            last - (last % 2)
        } else {
            last
        }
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
        let Position::Page(first) = self.position else {
            return Vec::new();
        };
        if self.page_count == 0 {
            return Vec::new();
        }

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
        match self.position {
            Position::FrontCover => self.page_count > 0,
            // Any content state can move to the next content state or close
            // onto the synthetic back cover.
            Position::Page(_) => true,
            Position::BackCover => false,
        }
    }

    fn can_prev(&self) -> bool {
        match self.position {
            Position::FrontCover => false,
            Position::Page(_) => true,
            Position::BackCover => self.page_count > 0,
        }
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
    fn auto_mode_starts_closed_on_synthetic_front_cover() {
        let state = session(10, 1200.0).state();
        assert!(state.spread);
        assert!(state.at_front_cover);
        assert!(!state.at_back_cover);
        assert_eq!(state.visible_pages, Vec::<PageIndex>::new());
        assert!(state.can_next);
        assert!(!state.can_prev);
    }

    #[test]
    fn auto_mode_is_single_on_narrow_viewport() {
        let state = session(10, 700.0).state();
        assert!(!state.spread);
        assert!(state.at_front_cover);
        assert_eq!(state.visible_pages, Vec::<PageIndex>::new());
        assert!(state.can_next);
    }

    #[test]
    fn next_page_opens_cover_then_shows_all_pages_inside() {
        let mut s = session(10, 1200.0);
        let opened = s.dispatch(ReaderAction::NextPage);
        assert_eq!(opened.current_page, 0);
        assert_eq!(opened.visible_pages, vec![0, 1]);
        assert!(!opened.at_front_cover);

        let next = s.dispatch(ReaderAction::NextPage);
        assert_eq!(next.current_page, 2);
        assert_eq!(next.visible_pages, vec![2, 3]);
    }

    #[test]
    fn previous_from_first_spread_closes_to_front_cover() {
        let mut s = session(10, 1200.0);
        s.dispatch(ReaderAction::NextPage);
        let state = s.dispatch(ReaderAction::PrevPage);
        assert!(state.at_front_cover);
        assert_eq!(state.visible_pages, Vec::<PageIndex>::new());
        assert!(!state.can_prev);
    }

    #[test]
    fn even_page_count_ends_on_synthetic_back_cover() {
        let mut s = session(12, 1200.0);
        for _ in 0..6 {
            let state = s.dispatch(ReaderAction::NextPage);
            assert!(!state.at_back_cover);
        }
        let last_spread = s.state();
        assert_eq!(last_spread.visible_pages, vec![10, 11]);
        assert!(last_spread.can_next);

        let back = s.dispatch(ReaderAction::NextPage);
        assert!(back.at_back_cover);
        assert_eq!(back.visible_pages, Vec::<PageIndex>::new());
        assert!(!back.can_next);
        assert!(back.can_prev);

        let prev = s.dispatch(ReaderAction::PrevPage);
        assert!(!prev.at_back_cover);
        assert_eq!(prev.visible_pages, vec![10, 11]);
    }

    #[test]
    fn two_page_document_shows_both_pages_inside_hardcover() {
        let mut s = session(2, 1200.0);
        assert!(s.state().at_front_cover);

        let spread = s.dispatch(ReaderAction::NextPage);
        assert_eq!(spread.visible_pages, vec![0, 1]);

        let back = s.dispatch(ReaderAction::NextPage);
        assert!(back.at_back_cover);
        assert_eq!(back.visible_pages, Vec::<PageIndex>::new());
        assert!(!back.can_next);

        let spread = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(spread.visible_pages, vec![0, 1]);

        let cover = s.dispatch(ReaderAction::PrevPage);
        assert!(cover.at_front_cover);
        assert!(!cover.can_prev);
    }

    #[test]
    fn odd_page_count_shows_last_page_then_back_cover() {
        let mut s = session(5, 1200.0);
        s.dispatch(ReaderAction::NextPage);
        s.dispatch(ReaderAction::NextPage);
        let last_spread = s.dispatch(ReaderAction::NextPage);
        assert_eq!(last_spread.visible_pages, vec![4]);

        let back = s.dispatch(ReaderAction::NextPage);
        assert!(back.at_back_cover);
        let prev = s.dispatch(ReaderAction::PrevPage);
        assert_eq!(prev.visible_pages, vec![4]);
    }

    #[test]
    fn single_mode_pages_flow_through_cover_to_back_cover() {
        let mut s = session(3, 700.0);
        assert!(s.state().at_front_cover);
        for expected in 0..3 {
            let state = s.dispatch(ReaderAction::NextPage);
            assert_eq!(state.visible_pages, vec![expected]);
        }
        let back = s.dispatch(ReaderAction::NextPage);
        assert!(back.at_back_cover);
        assert_eq!(s.dispatch(ReaderAction::PrevPage).visible_pages, vec![2]);
        s.dispatch(ReaderAction::PrevPage);
        s.dispatch(ReaderAction::PrevPage);
        let cover = s.dispatch(ReaderAction::PrevPage);
        assert!(cover.at_front_cover);
    }

    #[test]
    fn goto_normalizes_inside_pages_to_spread_start() {
        let mut s = session(12, 1200.0);
        assert_eq!(
            s.dispatch(ReaderAction::GoToPage(2)).visible_pages,
            vec![2, 3]
        );
        assert_eq!(
            s.dispatch(ReaderAction::GoToPage(10)).visible_pages,
            vec![10, 11]
        );
        assert_eq!(
            s.dispatch(ReaderAction::GoToPage(11)).visible_pages,
            vec![10, 11]
        );
        assert_eq!(s.dispatch(ReaderAction::GoToPage(99)).current_page, 10);
    }

    #[test]
    fn prev_page_does_not_underflow() {
        let mut s = session(5, 700.0);
        let state = s.dispatch(ReaderAction::PrevPage);
        assert!(state.at_front_cover);
        assert!(!state.can_prev);
    }

    #[test]
    fn rotating_pages_is_per_page_and_wraps() {
        let mut s = session(4, 1200.0);
        let state = s.dispatch(ReaderAction::RotatePage {
            page_index: 1,
            clockwise: true,
        });
        assert_eq!(state.visible_page_rotations, Vec::<u16>::new());
        assert_eq!(s.page_rotation(1), 90);
        assert_eq!(s.page_rotation(0), 0);
        assert_eq!(s.page_rotation(2), 0);

        let opened = s.dispatch(ReaderAction::NextPage);
        assert_eq!(opened.visible_pages, vec![0, 1]);
        assert_eq!(opened.visible_page_rotations, vec![0, 90]);

        let left = s.dispatch(ReaderAction::RotatePage {
            page_index: 0,
            clockwise: false,
        });
        assert_eq!(left.visible_page_rotations, vec![270, 90]);
        assert_eq!(s.page_rotation(0), 270);

        s.dispatch(ReaderAction::RotatePage {
            page_index: 0,
            clockwise: true,
        });
        s.dispatch(ReaderAction::RotatePage {
            page_index: 0,
            clockwise: true,
        });
        assert_eq!(s.page_rotation(0), 90);
        // Out-of-range pages are ignored.
        s.dispatch(ReaderAction::RotatePage {
            page_index: 99,
            clockwise: true,
        });
        assert_eq!(s.page_rotation(99), 0);
    }

    #[test]
    fn empty_document_has_no_visible_pages() {
        let state = session(0, 1200.0).state();
        assert!(state.at_front_cover);
        assert_eq!(state.visible_pages, Vec::<PageIndex>::new());
        assert!(!state.can_next);
        assert!(!state.can_prev);
    }
}
