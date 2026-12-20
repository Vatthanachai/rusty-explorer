//! Our own shell where there is none (Linux: docs/linux-plan.th.md, step 2). It replaces Explorer's desktop, taskbar, Alt+Tab and tray,
//! so it is left out as a whole, and this file takes the place of `mod.rs`: only what the rest of the app asks of it.

/// Whether the first command-line word makes the process the dock / shell host: never here.
pub fn is_host_arg(_first: Option<&str>) -> bool {
    false
}

pub mod desktop {
    // (the folder tree finds a folder by its typed letters with it)
    #[allow(dead_code)]
    pub mod typeahead;

    /// Whether our desktop is open as an ordinary window: there is none.
    pub fn window_open(_cx: &gpui_kit::App) -> bool {
        false
    }
}
