//! Where the pop-up windows (menus, flyouts, the list of a select box, the Status Center) open. On Windows and X11 a pop-up is a
//! window with a place on the screen. Wayland gives a program no place on the screen: such a window came up wherever the desktop put
//! new windows, for GNOME the top left corner. There a pop-up is hung on its owner window instead, and the desktop keeps it on the
//! screen.

use gpui_kit::popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions};
use gpui_kit::*;

/// Whether pop-ups are hung on their owner (Wayland) rather than placed on the screen.
pub(crate) fn needed(cx: &App) -> bool {
    cfg!(target_os = "linux") && cx.compositor_name() == "Wayland"
}

/// The kind of a pop-up whose top left corner belongs at `at` in `owner`'s window, `size` being that window's. `turn`: at the edge
/// of the screen it opens to the other side of `at` when it fits there (a menu at the pointer) instead of only moving in.
pub(crate) fn at(owner: AnyWindowHandle, at: Point<Pixels>, size: Size<Pixels>, turn: bool, cx: &App) -> WindowKind {
    if !needed(cx) {
        return WindowKind::PopUp;
    }
    let (anchor_rect, offset) = inside(Bounds::new(at, gpui_kit::size(px(1.), px(1.))), size);
    let mut constraint_adjustment = PopupConstraintAdjustment::SLIDE_X | PopupConstraintAdjustment::SLIDE_Y;
    if turn {
        constraint_adjustment |= PopupConstraintAdjustment::FLIP_X | PopupConstraintAdjustment::FLIP_Y;
    }
    // (a menu of a mirrored window opens to the left of the pointer)
    let gravity = if turn && crate::rtl::mirrored() { PopupGravity::BottomLeft } else { PopupGravity::BottomRight };
    WindowKind::AnchoredPopup(PopupOptions {
        parent: owner,
        anchor_rect,
        anchor: PopupAnchor::TopLeft,
        gravity,
        constraint_adjustment,
        offset,
        // it has the keyboard, and a press elsewhere closes it
        grab: true,
    })
}

/// The kind of a submenu at `bounds` beside the menu level `parent` at `beside` (the same coordinates). It takes no grab: the keys
/// stay with the first level, as on Windows.
pub(crate) fn submenu(parent: AnyWindowHandle, beside: Bounds<Pixels>, bounds: Bounds<Pixels>, cx: &App) -> WindowKind {
    if !needed(cx) {
        return WindowKind::PopUp;
    }
    let to_the_left = bounds.origin.x < beside.origin.x;
    let row = Bounds::new(point(px(0.), bounds.origin.y - beside.origin.y), size(beside.size.width, px(1.)));
    let (anchor_rect, mut offset) = inside(row, beside.size);
    let (anchor, gravity) = if to_the_left {
        offset.x = bounds.right() - beside.left();
        (PopupAnchor::TopLeft, PopupGravity::BottomLeft)
    } else {
        offset.x = bounds.left() - beside.right();
        (PopupAnchor::TopRight, PopupGravity::BottomRight)
    };
    WindowKind::AnchoredPopup(PopupOptions {
        parent,
        anchor_rect,
        anchor,
        gravity,
        constraint_adjustment: PopupConstraintAdjustment::FLIP_X | PopupConstraintAdjustment::SLIDE_X | PopupConstraintAdjustment::SLIDE_Y,
        offset,
        grab: false,
    })
}

/// `rect` moved into a window of `size`, which must hold it, and how far it was moved from where it belongs.
fn inside(rect: Bounds<Pixels>, size: Size<Pixels>) -> (Bounds<Pixels>, Point<Pixels>) {
    let hold = |at: Pixels, len: Pixels, room: Pixels| at.min(room - len).max(px(0.));
    let origin = point(hold(rect.origin.x, rect.size.width, size.width), hold(rect.origin.y, rect.size.height, size.height));
    (Bounds::new(origin, rect.size), rect.origin - origin)
}

/// The windows of a menu in the order they are to be closed. Wayland wants a pop-up gone before the one it hangs on.
pub(crate) fn closing_order<T>(mut wins: Vec<T>) -> Vec<T> {
    if cfg!(target_os = "linux") {
        wins.reverse();
    }
    wins
}

#[cfg(test)]
mod tests {
    // not `*`: GPUI has a `test` of its own
    use super::inside;
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn a_place_outside_the_owner_is_kept_as_an_offset() {
        let owner = size(px(800.), px(600.));
        let one = size(px(1.), px(1.));
        let (r, off) = inside(Bounds::new(point(px(300.), px(200.)), one), owner);
        assert_eq!((r.origin, off), (point(px(300.), px(200.)), point(px(0.), px(0.))));
        let (r, off) = inside(Bounds::new(point(px(-20.), px(650.)), one), owner);
        assert_eq!((r.origin, off), (point(px(0.), px(599.)), point(px(-20.), px(51.))));
    }
}
