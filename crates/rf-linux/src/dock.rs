//! The parts of rf-win's dock that are only arithmetic and that rf-app uses outside the dock too: the rectangle menus are placed
//! with, the size the settings file keeps, the spring of the animations. The dock itself is Windows' alone: rf-app leaves it out on
//! Linux (its `dock/off.rs`). The files are rf-win's own, as in `lib.rs`.

// (`hover` and `magnify`: what the tests of `size` are written with)
#[path = "../../rf-win/src/dock/hover.rs"]
pub mod hover;
#[path = "../../rf-win/src/dock/layout.rs"]
pub mod layout;
#[path = "../../rf-win/src/dock/magnify.rs"]
pub mod magnify;
#[path = "../../rf-win/src/dock/size.rs"]
pub mod size;
#[path = "../../rf-win/src/dock/size_live.rs"]
pub mod size_live;
#[path = "../../rf-win/src/dock/spring.rs"]
pub mod spring;
// (what `size_live` works out the widest right island with)
#[path = "../../rf-win/src/dock/tray_order.rs"]
pub mod tray_order;
#[path = "../../rf-win/src/dock/tray_strip.rs"]
pub mod tray_strip;

/// rf-win's `monitors` asks Windows which monitor a window is on, by its handle. Linux gives rf-app no handle (see `window`): rf-app
/// takes the display GPUI reports.
pub mod monitors {
    pub fn monitor_of_window(_hwnd: isize) -> Option<isize> {
        None
    }
}
