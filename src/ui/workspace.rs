//! Rune owns the workspace flex tree. Its boxes are also the clip and hit-test
//! bounds for the native widgets. No second window, event loop or GPU surface.

use egui::{Pos2, Rect, Ui, UiBuilder, vec2};
use rune_core::tok::space;
use rune_taffy::prelude::{
    AvailableSpace, CompactStyle, FlexDirection, LayoutEngine, Size, SlotId, Style, length,
};

use super::{calendar, calls, chat_list, rail, teams};
use crate::{app::App, model::Section, theme};

pub(crate) struct Workspace {
    tree: LayoutEngine,
    last: Option<(Rect, f32, Regions)>,
}

#[derive(Clone, Copy)]
struct Regions {
    sidebar: Rect,
    header: Rect,
    tabs: [Rect; 4],
    list: Rect,
    footer: Rect,
    content: Rect,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            tree: LayoutEngine::new(),
            last: None,
        }
    }
}

fn node(tree: &mut LayoutEngine, key: u32, style: Style, children: &[SlotId]) -> SlotId {
    let mark = tree.begin_children();
    for &child in children {
        tree.push_child(child);
    }
    // A resize can change descendants even when a parent's style is stable.
    tree.sync_node(
        key.into(),
        key,
        CompactStyle::from_style(style),
        None,
        false,
        mark,
        !children.is_empty(),
    )
    .0
}

fn height(points: f32) -> Style {
    Style {
        size: Size {
            width: rune_taffy::prelude::auto(),
            height: length(points),
        },
        flex_shrink: 0.0,
        ..Style::DEFAULT
    }
}

fn flexible() -> Style {
    Style {
        flex_grow: 1.0,
        flex_basis: length(0.0),
        ..Style::DEFAULT
    }
}

impl Workspace {
    fn layout(&mut self, bounds: Rect, preferred: f32) -> Regions {
        if let Some((old, width, regions)) = self.last
            && old == bounds
            && width == preferred
        {
            return regions;
        }
        let tree = &mut self.tree;
        tree.begin_commit();
        let header = node(tree, 0, height(theme::HEADER_HEIGHT), &[]);
        let tabs = [1, 2, 3, 4].map(|key| node(tree, key, flexible(), &[]));
        let nav = node(
            tree,
            5,
            Style {
                padding: rune_taffy::prelude::Rect {
                    left: length(space::S2),
                    right: length(space::S2),
                    bottom: length(space::S3),
                    top: length(0.),
                },
                ..height(60.0)
            },
            &tabs,
        );
        let list = node(tree, 6, flexible(), &[]);
        let footer = node(tree, 7, height(60.0), &[]);
        // Constrain the visible pane, never overwrite the preferred width on resize.
        let width = preferred
            .clamp(220.0, 520.0)
            .min((bounds.width() - 416.0).max(220.0));
        let sidebar = node(
            tree,
            8,
            Style {
                flex_direction: FlexDirection::Column,
                flex_basis: length(width),
                flex_shrink: 0.0,
                ..Style::DEFAULT
            },
            &[header, nav, list, footer],
        );
        let content = node(tree, 9, flexible(), &[]);
        let mut root = node(
            tree,
            10,
            Style {
                size: Size {
                    width: length(bounds.width()),
                    height: length(bounds.height()),
                },
                ..Style::DEFAULT
            },
            &[sidebar, content],
        );
        // All eleven slots are permanent, so there are no retired slots to compact.
        tree.end_commit(&mut root, |_, _| unreachable!());
        tree.compute_layout(
            root,
            Size {
                width: AvailableSpace::Definite(bounds.width()),
                height: AvailableSpace::Definite(bounds.height()),
            },
            |inputs, _, style| rune_taffy::compute_leaf_layout(inputs, style, |_, _| Size::ZERO),
        );
        let rect = |slot, origin: Pos2| {
            let b = tree.box_layout(slot);
            Rect::from_min_size(origin + vec2(b.x, b.y), vec2(b.w, b.h))
        };
        let sidebar = rect(sidebar, bounds.min);
        let nav = rect(nav, sidebar.min);
        let regions = Regions {
            sidebar,
            header: rect(header, sidebar.min),
            tabs: tabs.map(|tab| rect(tab, nav.min)),
            list: rect(list, sidebar.min),
            footer: rect(footer, sidebar.min),
            content: rect(content, bounds.min),
        };
        self.last = Some((bounds, preferred, regions));
        regions
    }
}

fn region(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
    child.shrink_clip_rect(rect);
    child
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let bounds = ui.available_rect_before_wrap();
    let r = app.workspace.layout(bounds, app.settings.sidebar_width);
    let p = app.palette;
    ui.painter().rect_filled(r.sidebar, 0, p.panel);
    rail::show(app, ui, r.header, r.tabs, r.footer);
    let mut list = region(ui, "sidebar-list", r.list);
    match app.section {
        Section::Chats => chat_list::show(app, &mut list),
        Section::Teams => teams::show(app, &mut list),
        Section::Calendar => calendar::list(app, &mut list),
        Section::Calls => calls::list(app, &mut list),
    }
    let mut content = region(ui, "content", r.content);
    if app.call.is_some() {
        super::callbar::panel(app, &mut content, false);
    }
    super::main(app, &mut content);
    let seam = r.sidebar.right();
    let handle = Rect::from_center_size(r.sidebar.right_center(), vec2(6.0, r.sidebar.height()));
    let response = ui
        .interact(handle, ui.id().with("resize-sidebar"), egui::Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let active = response.hovered() || response.dragged();
    ui.painter().vline(
        seam,
        r.sidebar.y_range(),
        egui::Stroke::new(1.0, if active { p.secondary } else { p.outline }),
    );
    if response.dragged()
        && let Some(pos) = response.interact_pointer_pos()
    {
        app.settings.sidebar_width = (pos.x - bounds.left()).round().clamp(220.0, 520.0);
    }
    if response.drag_stopped() {
        app.mark_settings_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_layout_preserves_split_and_skips_stable_frames() {
        let mut workspace = Workspace::default();
        for width in [1280., 720., 1280.] {
            let bounds = Rect::from_min_size(egui::pos2(5., 30.), vec2(width, 480.));
            let r = workspace.layout(bounds, 460.);
            assert_eq!(r.content.right(), bounds.right());
            assert!(r.content.width() >= 416.);
            assert_eq!(r.sidebar.width(), if width == 720. { 304. } else { 460. });
            assert_eq!(r.footer.top(), r.list.bottom());
            assert_eq!(r.footer.bottom(), bounds.bottom());
            assert_eq!(r.tabs[0].top(), r.header.bottom());
            assert!(r.tabs[3].bottom() <= r.list.top());
            workspace.tree.reset_computed_nodes();
            workspace.layout(bounds, 460.);
            assert_eq!(workspace.tree.total_computed_nodes(), 0);
        }
    }
}
