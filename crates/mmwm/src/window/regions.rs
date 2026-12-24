//! The big parts of the window as views of their own: the sidebar, the page and the right panel are kept as they
//! were drawn until something they show changes. The title bar and the composer are drawn with the window's
//! frame, which is cheap, so a typed letter or a turning ring never draws the chat again.
//!
//! `cx.notify()` on the window draws everything again (always right, for things you do). What happens many times
//! a second (typing, streaming, the pulse) calls `redraw` with the one region it touches.

use gpui_kit::*;

use super::MmwmWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// The title bar, the composer and the overlays: drawn with the window each time.
    Frame,
    Sidebar,
    Page,
    Panel,
}

pub struct RegionView {
    region: Region,
    owner: WeakEntity<MmwmWindow>,
}

impl Render for RegionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let region = self.region;
        self.owner.update(cx, |this, cx| this.render_region(region, window, cx)).unwrap_or_else(|_| div().into_any_element())
    }
}

pub struct Regions {
    pub frame: Entity<RegionView>,
    pub sidebar: Entity<RegionView>,
    pub page: Entity<RegionView>,
    pub panel: Entity<RegionView>,
}

impl Regions {
    pub fn new(cx: &mut Context<MmwmWindow>) -> Self {
        let owner = cx.weak_entity();
        let mut view = |region: Region| {
            let owner = owner.clone();
            cx.new(|_| RegionView { region, owner })
        };
        Self { frame: view(Region::Frame), sidebar: view(Region::Sidebar), page: view(Region::Page), panel: view(Region::Panel) }
    }

    fn of(&self, region: Region) -> &Entity<RegionView> {
        match region {
            Region::Frame => &self.frame,
            Region::Sidebar => &self.sidebar,
            Region::Page => &self.page,
            Region::Panel => &self.panel,
        }
    }
}

/// A region that keeps what it drew; it fills the box it is put in.
pub fn kept(view: &Entity<RegionView>) -> impl IntoElement + use<> {
    view.clone().cached(StyleRefinement::default().size_full())
}

impl MmwmWindow {
    pub(crate) fn redraw(&self, region: Region, cx: &mut Context<Self>) {
        self.regions.of(region).update(cx, |_, cx| cx.notify());
    }

    pub(super) fn redraw_everything(&self, cx: &mut Context<Self>) {
        for region in [Region::Frame, Region::Sidebar, Region::Page, Region::Panel] {
            self.redraw(region, cx);
        }
    }

    /// The shown thread or Home changed, but not the sidebar.
    pub(crate) fn redraw_page_parts(&self, cx: &mut Context<Self>) {
        for region in [Region::Frame, Region::Page, Region::Panel] {
            self.redraw(region, cx);
        }
    }
}
