//! Settings → Dock: the dock's settings on a page of their own.
//!
//! THE ONE SWITCH. `dock_enabled` starts the dock with everything it needs: Start, search and the control centre, our desktop, the
//! programs' tray icons, Windows' taskbar hidden while it runs, the Windows key and Alt+Tab (`dock/parts.rs` is the rule). The parts
//! have no switches here any more; their old settings stay in the file as overrides, and the page says in one line which of them the
//! file holds off, with a button that clears them. A part that could not start is told under the switch (`dock/parts_status.rs`).
//!
//! The page is built from ONE list, [`entries`]:
//! every `dock_*` setting that has a control, with the section it sits in, what it needs, and the texts. The page
//! draws that list and nothing else, and the Settings search reads the same cards (every card builder notes its title and
//! description for the index), so the page and the index cannot drift apart. The list itself is plain data and is tested without a
//! window: no setting left out, none twice, every switch wired to its own field, the dependency on the dock.

use gpui_kit::assets::IconName as L;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::dock::{parts, parts_status};
use crate::dock::size_pref::DockSizePref;
use crate::settings::{self, DockAppsWhere, DockMagnify, DockMaximizedBackdrop, Settings};
use crate::settings_view::{button, card_body, dropdown, dropdown_with_disabled, section, shell, sub, sw, switch};
use crate::t;
use crate::theme::Palette;

/// The groups of the page, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    General,
    Left,
    Middle,
    Right,
}

impl Section {
    /// The Settings sub-page a section's settings are on (each island its own, `settings_nav`).
    pub(crate) fn sub(self) -> crate::settings_nav::Sub {
        use crate::settings_nav::Sub;
        match self {
            Section::General => Sub::DockGeneral,
            Section::Left => Sub::DockLeft,
            Section::Middle => Sub::DockMiddle,
            Section::Right => Sub::DockRight,
        }
    }

    pub(crate) const ALL: [Section; 4] = [Section::General, Section::Left, Section::Middle, Section::Right];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Section::General => t!("GENERAL"),
            Section::Left => t!("LEFT ISLAND"),
            Section::Middle => t!("MIDDLE ISLAND"),
            Section::Right => t!("RIGHT ISLAND"),
        }
    }

    /// The title where the Dock is: on the right edge of the screen its islands stand top, middle and bottom (issue 907: "LEFT
    /// ISLAND" named the island at the top).
    pub(crate) fn title_at(self, position: crate::settings::DockPosition) -> &'static str {
        match (self, position) {
            (Section::Left, crate::settings::DockPosition::Right) => t!("TOP ISLAND"),
            (Section::Right, crate::settings::DockPosition::Right) => t!("BOTTOM ISLAND"),
            _ => self.title(),
        }
    }
}

/// What a setting needs before it does anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    /// Nothing: it is the switch that starts the dock.
    Nothing,
    /// The dock runs: the islands, the panels and the shell host are all one process, started only by the dock switch.
    DockOn,
}

impl Needs {
    /// Whether the control can be used with these settings.
    pub(crate) fn met(self, s: &Settings) -> bool {
        match self {
            Needs::Nothing => true,
            Needs::DockOn => s.dock_enabled,
        }
    }

    /// The one line shown under a control that cannot be used yet.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Needs::Nothing => "",
            Needs::DockOn => t!("The dock is off: this setting only works while the dock runs. Use the dock switch at the top of the page to turn it on."),
        }
    }
}

/// "rustyfiles as the Windows shell" was turned on: the Dock is the shell from the next sign-in, so its switch goes on too (issue 1085:
/// the shell's host ran with the switch off, its parts off). The shell's own dock holds it on whatever the file says
/// (`dock::parts::hold_on_as_shell`); this keeps the page saying the same.
pub fn switch_on_for_shell(cx: &mut App) {
    crate::settings::update(cx, |s| s.dock_enabled = true);
}

/// The control of an entry, with how it reads and writes its own field (the tests check that it touches that field and no other).
#[derive(Clone, Copy)]
pub(crate) enum Control {
    /// A switch on a boolean setting.
    Switch(fn(&Settings) -> bool, fn(&mut Settings, bool)),
    /// The size slider (`dock::size_slider`, which writes the field itself): the setter is what ties the entry to its field in the tests.
    Size(fn(&Settings) -> DockSizePref, #[cfg_attr(not(test), allow(dead_code))] fn(&mut Settings, DockSizePref)),
    Magnify(fn(&Settings) -> DockMagnify, fn(&mut Settings, DockMagnify)),
    /// Backdrop behind the Dock when a window is maximised and space is reserved (a dropdown); the setter ties the entry to its field in the tests while the live control uses [`Settings::set_dock_maximized_backdrop`].
    MaximizedBackdrop(fn(&Settings) -> DockMaximizedBackdrop, #[cfg_attr(not(test), allow(dead_code))] fn(&mut Settings, DockMaximizedBackdrop)),
    /// Which dock shows which running app (a dropdown).
    AppsWhere(fn(&Settings) -> DockAppsWhere, fn(&mut Settings, DockAppsWhere)),
    /// The left island's search (a dropdown).
    Search(fn(&Settings) -> crate::settings::DockSearch, fn(&mut Settings, crate::settings::DockSearch)),
    City(fn(&Settings) -> &str, fn(&mut Settings, String)),
    /// The apps the dock leaves out ("chrome.exe, Spotify"): a text asked for in a window of its own, like the city, but with
    /// nothing of the weather in it.
    Apps(fn(&Settings) -> &str, fn(&mut Settings, String)),
    /// A published calendar's address: a text asked for in a window of its own, shown on the page only as set or not (it is a
    /// secret: a screenshot of Settings must not give the calendar away).
    Calendar(fn(&Settings) -> &str, fn(&mut Settings, String)),
    /// A number from a short list (a dropdown): the islands' corner radius, the previews' size (issue 463).
    Pick(fn(&Settings) -> u8, fn(&mut Settings, u8), fn() -> Vec<(u8, String)>),
}

/// How an entry is drawn with the current settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowState {
    /// Fully usable.
    Live,
    /// The dock is off: dimmed, nothing to click, one line says why.
    Inert,
}

/// One setting of the page.
#[derive(Clone, Copy)]
pub(crate) struct Entry {
    /// The control's element id (kept as it was on the old page).
    pub id: &'static str,
    /// The field of `Settings` it changes (only the tests read it: they compare these with the fields the struct really has).
    #[cfg_attr(not(test), allow(dead_code))]
    pub field: &'static str,
    pub section: Section,
    pub needs: Needs,
    pub icon: L,
    pub title: &'static str,
    /// The description; none for the city, whose line shows the city (see [`city_line`]), and none for the list of apps, whose line
    /// shows the list.
    pub desc: Option<&'static str>,
    pub control: Control,
}

impl Entry {
    /// Whether the control works or is inert with these settings.
    pub(crate) fn state(&self, s: &Settings) -> RowState {
        if self.needs.met(s) { RowState::Live } else { RowState::Inert }
    }
}

/// What the size slider does, under its title.
pub(crate) fn size_desc() -> &'static str {
    t!("The whole Dock grows or shrinks by the percentage you choose with the slider: the islands, icons, search field, clock, tray icons and gaps. 100% is the Dock as it always was. While you drag, a running Dock changes with you; the band reserved on screen and the sharpness of the icons update when you let go.")
}

/// The intro at the top of the page.
pub(crate) fn intro() -> &'static str {
    t!("The dock is three floating islands at the bottom of the screen: Start and search, apps, system icons and the clock. One switch turns it on and brings everything it needs. It is off by default.")
}

/// The dock settings the page shows (and the Settings search reads), in the order of the page: all of them, less the HyperTask
/// switch while add-ons are off (`addons::ENABLED`): without the add-on it could only ever open Windows' Task Manager.
pub(crate) fn entries() -> Vec<Entry> {
    all_entries().into_iter().filter(|e| crate::addons::ENABLED || e.field != "dock_hypertask").collect()
}

/// Every dock setting that has a control, in the order of the page, whether shown now or not.
fn all_entries() -> Vec<Entry> {
    use Section::*;
    #[allow(clippy::too_many_arguments)]
    fn e(
        id: &'static str,
        field: &'static str,
        section: Section,
        needs: Needs,
        icon: L,
        title: &'static str,
        desc: Option<&'static str>,
        control: Control,
    ) -> Entry {
        Entry { id, field, section, needs, icon, title, desc, control }
    }
    let dock = Needs::DockOn;
    vec![
        // ---- GENEL
        e(
            "dock-show",
            "dock_enabled",
            General,
            Needs::Nothing,
            L::PanelBottom,
            parts::switch_title(),
            Some(parts::switch_description()),
            Control::Switch(|s| s.dock_enabled, |s, v| s.dock_enabled = v),
        ),
        e(
            "dock-reserve",
            "dock_reserve",
            General,
            dock,
            L::AppWindow,
            t!("Keep windows from going under the dock"),
            Some(t!("Maximised windows stop above the dock. When off, the dock only floats on top of windows.")),
            Control::Switch(|s| s.dock_reserve, |s, v| s.dock_reserve = v),
        ),
        e(
            "dock-maximized-backdrop",
            "dock_maximized_backdrop",
            General,
            dock,
            L::Layers,
            t!("Dock backdrop when maximized"),
            Some(t!("Places a full-width blurred, solid, or merged glass bar behind the dock when space is reserved and a window is maximized.")),
            Control::MaximizedBackdrop(|s| s.dock_maximized_backdrop, |s, v| s.dock_maximized_backdrop = v),
        ),
        e(
            "dock-backdrop-always",
            "dock_backdrop_always",
            General,
            dock,
            L::Layers,
            t!("Always one bar"),
            Some(t!("When a backdrop style is chosen, keeps the full-width bar behind the dock even without a maximized window (still hides in full screen and when auto-hidden).")),
            Control::Switch(|s| s.dock_backdrop_always, |s, v| s.dock_backdrop_always = v),
        ),
        e(
            "dock-taskbar-fully-hidden",
            "shell_taskbar_fully_hidden",
            General,
            dock,
            L::PanelBottom,
            t!("Keep the Windows taskbar fully hidden"),
            Some(t!("The Windows taskbar does not come up when the pointer reaches the screen's edge. When off, Windows' auto-hide is turned on and the taskbar can appear at the edge.")),
            Control::Switch(|s| s.shell_taskbar_fully_hidden, |s, v| s.shell_taskbar_fully_hidden = v),
        ),
        e(
            "dock-position",
            "dock_position",
            General,
            dock,
            L::PanelRight,
            t!("Dock on the right edge"),
            Some(t!("Move the dock to the right edge. When off, it stays at the bottom.")),
            Control::Switch(|s| s.dock_position == crate::settings::DockPosition::Right, |s, v| s.dock_position = if v { crate::settings::DockPosition::Right } else { crate::settings::DockPosition::Bottom }),
        ),
        e(
            "dock-size",
            "dock_size",
            General,
            dock,
            L::Maximize2,
            t!("Dock size"),
            Some(size_desc()),
            Control::Size(|s| s.dock_size, |s, v| s.dock_size = v),
        ),
        e(
            "dock-side-tall",
            "dock_side_tall",
            General,
            dock,
            L::ChevronsUpDown,
            t!("Side islands as tall as the Dock"),
            Some(t!("The left and the right island are drawn as tall as the middle one. When off they are lower. While the Dock is thin because a window is maximised, all three are thin.")),
            Control::Switch(|s| s.dock_side_tall, |s, v| s.dock_side_tall = v),
        ),
        e(
            "dock-autohide",
            "dock_autohide",
            General,
            dock,
            L::ArrowDownToLine,
            t!("Hide the dock automatically"),
            Some(t!("The dock waits below the bottom of the screen, comes up when the pointer reaches the bottom edge and goes away again when the pointer leaves it. While on, it reserves no room for windows.")),
            Control::Switch(|s| s.dock_autohide, |s, v| s.dock_autohide = v),
        ),
        e(
            "dock-autohide-windows",
            "dock_autohide_windows",
            General,
            dock,
            L::AppWindow,
            t!("Hide only when a window covers the dock"),
            Some(t!("With auto-hide on, the dock hides only when a window reaches where it stands, and comes back by itself when that window is minimised, closed or moved away.")),
            Control::Switch(|s| s.dock_autohide_windows, |s, v| s.dock_autohide_windows = v),
        ),
        e(
            "dock-autohide-delay",
            "dock_autohide_delay",
            General,
            dock,
            L::Timer,
            t!("Wait before hiding"),
            Some(t!("With auto-hide on: how long the Dock waits after the pointer leaves it before it hides.")),
            Control::Pick(|s| s.dock_autohide_delay, |s, v| s.dock_autohide_delay = v, autohide_delay_choices),
        ),
        e(
            "dock-autohide-slide",
            "dock_autohide_slide",
            General,
            dock,
            L::MoveVertical,
            t!("Slide away"),
            Some(t!("With auto-hide on, the Dock slides down over the edge of the screen and slides back up instead of vanishing at once.")),
            Control::Switch(|s| s.dock_autohide_slide, |s, v| s.dock_autohide_slide = v),
        ),
        e(
            "dock-opaque",
            "dock_opaque",
            General,
            dock,
            L::Square,
            t!("Solid background"),
            Some(t!("The islands are drawn on a solid, opaque fill instead of glass: icons stand out better over a busy wallpaper or windows.")),
            Control::Switch(|s| s.dock_opaque, |s, v| s.dock_opaque = v),
        ),
        e(
            "dock-adaptive-tone",
            "dock_adaptive_tone",
            General,
            dock,
            L::SunMoon,
            t!("Glass follows what is behind it"),
            Some(t!("On: over a bright window or wallpaper an island turns to light glass with dark text. Off: the glass always follows the theme.")),
            Control::Switch(|s| s.dock_adaptive_tone, |s, v| s.dock_adaptive_tone = v),
        ),
        e(
            "dock-performance",
            "dock_performance",
            General,
            dock,
            L::Gauge,
            t!("Performance mode"),
            Some(t!("The Dock skips its motions and is drawn on a solid fill instead of glass: less work while a game keeps the graphics card busy.")),
            Control::Switch(|s| s.dock_performance, |s, v| s.dock_performance = v),
        ),
        e(
            "dock-show-desktop",
            "dock_show_desktop",
            General,
            dock,
            L::Monitor,
            t!("Show desktop strip"),
            Some(t!("A thin strip at the right end of the right island, after the bell: a click minimizes every window and shows the desktop, the next click brings them back.")),
            Control::Switch(|s| s.dock_show_desktop, |s, v| s.dock_show_desktop = v),
        ),
        e(
            "dock-gap-menu",
            "dock_gap_menu",
            General,
            dock,
            L::MousePointer,
            t!("Dock menu in the gap between islands"),
            Some(t!("A right click in the gap between the dock's islands, or in the thin strip between the dock and the screen's edge, opens the dock's own menu instead of the desktop's. While on, a left click and the wheel there do not reach the window or the desktop behind it; a dragged file is still dropped on what is behind.")),
            Control::Switch(|s| s.dock_gap_menu, |s, v| s.dock_gap_menu = v),
        ),
        e(
            "dock-hypertask",
            "dock_hypertask",
            General,
            dock,
            L::Activity,
            t!("Open HyperTask instead of Windows' Task Manager"),
            Some(t!("Task Manager in the Dock's right-click menu and in Start opens HyperTask when it is installed (Settings › Add-ons). Without it, Windows' Task Manager opens as before.")),
            Control::Switch(|s| s.dock_hypertask, |s, v| s.dock_hypertask = v),
        ),
        e(
            "dock-tray-compact",
            "dock_tray_compact",
            General,
            dock,
            L::LayoutGrid,
            t!("Compact tray"),
            Some(t!("The tray icons of the right island stand closer together; more icons fit in the same room. Applies only to the program icons shown on the island, not to those in the ^ panel or Windows' own indicators (network, sound, security).")),
            Control::Switch(|s| s.dock_tray_compact, |s, v| s.dock_tray_compact = v),
        ),
        e(
            "dock-pins-left",
            "dock_pins_left",
            General,
            dock,
            L::PanelLeft,
            if crate::settings::dock_on_right() { t!("Pinned apps that aren't running at the top") } else { t!("Pinned apps that aren't running on the left") },
            Some(t!("Pinned apps that aren't open stand in the left island as launchers; the middle island holds only the running apps.")),
            Control::Switch(|s| s.dock_pins_left, |s, v| s.dock_pins_left = v),
        ),
        e(
            "dock-labels",
            "dock_labels",
            General,
            dock,
            L::CaseSensitive,
            t!("Names under the icons"),
            Some(t!("The middle island shows each app's name under its icon.")),
            Control::Switch(|s| s.dock_labels, |s, v| s.dock_labels = v),
        ),
        e(
            "dock-tray-two-rows",
            "dock_tray_two_rows",
            General,
            dock,
            L::Rows2,
            t!("Tray in two rows"),
            Some(t!("The tray icons in the right island keep their usual size and stand in two rows: twice as many fit the same width. Applies only to the program icons shown on the island, not to those in the ^ panel or Windows' own indicators (network, sound, security).")),
            Control::Switch(|s| s.dock_tray_two_rows, |s, v| s.dock_tray_two_rows = v),
        ),
        e(
            "dock-all-monitors",
            "dock_all_monitors",
            General,
            dock,
            L::Monitor,
            t!("Show the dock on every monitor"),
            Some(t!("With more than one monitor, every monitor gets a dock at its bottom: the Start logo and search, the apps, the clock and the bell. The weather, the tray icons and the network and volume buttons stay in the dock on the main monitor. On a narrow monitor the search field becomes a button first, then the bell goes. Off, or with one monitor, the dock is on the main monitor only.")),
            Control::Switch(|s| s.dock_all_monitors, |s, v| s.dock_all_monitors = v),
        ),
        e(
            "dock-magnify",
            "dock_magnify",
            General,
            dock,
            L::ZoomIn,
            t!("Icon magnification"),
            Some(t!("With the pointer over the dock the icons grow like the Mac's dock: Subtle up to 1.25 times, Full up to 1.55 times.")),
            Control::Magnify(|s| s.dock_magnify, |s, v| s.dock_magnify = v),
        ),
        e(
            "dock-lively",
            "dock_lively",
            General,
            dock,
            L::Sparkles,
            t!("Lively animations"),
            Some(t!("As the icons grow, and as a dragged icon slides into its place, they go a little past where they are going and spring back.")),
            Control::Switch(|s| s.dock_lively, |s, v| s.dock_lively = v),
        ),
        e(
            "dock-lock-icons",
            "dock_lock_icons",
            General,
            dock,
            L::Lock,
            t!("Lock the icons"),
            Some(t!("Dragging the dock's icons does not move them, so their order is not changed by accident.")),
            Control::Switch(|s| s.dock_lock_icons, |s, v| s.dock_lock_icons = v),
        ),
        e(
            "dock-corner-radius",
            "dock_corner_radius",
            General,
            dock,
            L::Square,
            t!("Corner roundness"),
            Some(t!("The corners of the Dock's islands.")),
            Control::Pick(|s| s.dock_corner_radius, |s, v| s.dock_corner_radius = v, radius_choices),
        ),
        e(
            "dock-preview-size",
            "dock_preview_size",
            General,
            dock,
            L::Maximize,
            t!("Preview size"),
            Some(t!("The window previews that open when the pointer rests on an app in the Dock.")),
            Control::Pick(|s| s.dock_preview_size, |s, v| s.dock_preview_size = v, preview_choices),
        ),
        e(
            "dock-scroll-volume",
            "dock_scroll_volume",
            General,
            dock,
            L::Volume1,
            t!("Scroll over an icon to change the app's volume"),
            Some(t!("Turning the mouse wheel over a running app's Dock icon turns only that app's volume up or down; the level is shown on the icon for a moment. Nothing changes for an app that has not played any sound yet.")),
            Control::Switch(|s| s.dock_scroll_volume, |s, v| s.dock_scroll_volume = v),
        ),
        e(
            "dock-switcher-hover-selects",
            "dock_switcher_hover_selects",
            General,
            dock,
            L::MousePointer,
            t!("Alt+Tab: the mouse chooses a card"),
            Some(t!("While Alt+Tab is open, the card under the pointer is selected and letting go of Alt goes to that window. Off, the mouse only lights a card and the selection stays with the keys.")),
            Control::Switch(|s| s.dock_switcher_hover_selects, |s, v| s.dock_switcher_hover_selects = v),
        ),
        // (the name of the setting is still `dock_start_grow`: it was the Start panel's, and now every panel's)
        e(
            "dock-start-grow",
            "dock_start_grow",
            General,
            dock,
            L::Sparkles,
            t!("Panels grow out of the islands"),
            Some(t!("When Start, the control centre, the calendar, the notifications or the hidden icons open, the island they belong to grows upwards into the panel, and shrinks back into the island when it closes. The right island's icons, clock and bell stay where they are as the panel's bottom row and keep working: pressing the open panel's button closes it, pressing another button of the row switches to that panel (the first shrinks, the new one grows). When off, the panels open as before, as separate windows above the islands. With animations off they open in one frame.")),
            Control::Switch(|s| s.dock_start_grow, |s, v| s.dock_start_grow = v),
        ),
        // ---- SOL ADA
        e(
            "dock-own-start",
            "dock_own_start",
            Left,
            dock,
            L::Search,
            t!("Use the rustyfiles Start menu"),
            Some(t!("The dock's logo and search field open the rustyfiles Start panel instead of Windows' Start menu. When off, Windows' Start menu and the quick search open.")),
            Control::Switch(|s| s.dock_own_start, |s, v| s.dock_own_start = v),
        ),
        e(
            "dock-start-main-only",
            "dock_start_main_only",
            Left,
            dock,
            L::Monitor,
            t!("Start on the main screen only"),
            Some(t!("With a Dock on every screen, the Start button is on the main screen's Dock only, and Start always opens there.")),
            Control::Switch(|s| s.dock_start_main_only, |s, v| s.dock_start_main_only = v),
        ),
        e(
            "dock-start-recommended",
            "dock_start_recommended",
            Left,
            dock,
            L::Clock,
            t!("Recommended in Start"),
            Some(t!("The Start panel shows the documents you opened most recently (with when you opened them) under the pinned apps. When off, the section is not drawn and the pinned apps take its room.")),
            Control::Switch(|s| s.dock_start_recommended, |s, v| s.dock_start_recommended = v),
        ),
        e(
            "dock-search",
            "dock_search",
            Left,
            dock,
            L::Search,
            t!("Search #2"),
            Some(t!("The left island's search: a box, its icon only, or none. The logo still opens Start.")),
            Control::Search(|s| s.dock_search, |s, v| s.dock_search = v),
        ),
        e(
            "dock-search-hyper",
            "dock_search_hypersearch",
            Left,
            dock,
            L::Search,
            t!("Search opens HyperSearch"),
            Some(t!("A click on the dock's search box or icon opens HyperSearch instead of Start. The logo still opens Start.")),
            Control::Switch(|s| s.dock_search_hypersearch, |s, v| s.dock_search_hypersearch = v),
        ),
        e("dock-city-edit", "dock_weather_city", Left, dock, L::MapPin, t!("Weather city"), None, Control::City(|s| s.dock_weather_city.as_str(), |s, v| s.dock_weather_city = v)),
        // ---- ORTA ADA
        e(
            "dock-hover-previews",
            "dock_hover_previews",
            Middle,
            dock,
            L::AppWindow,
            t!("Window previews on icons"),
            Some(t!("Rest the pointer on a running app's icon in the dock and its windows appear above it as live thumbnails: clicking a window brings it to the front, the x asks it to close.")),
            Control::Switch(|s| s.dock_hover_previews, |s, v| s.dock_hover_previews = v),
        ),
        e(
            "dock-preview-middle-close",
            "dock_preview_middle_close",
            Middle,
            dock,
            L::X,
            t!("Middle click closes a window in the preview"),
            Some(t!("A middle click (the wheel) on a window in the preview asks that window to close, as on the Windows taskbar.")),
            Control::Switch(|s| s.dock_preview_middle_close, |s, v| s.dock_preview_middle_close = v),
        ),
        e(
            "dock-app-menu",
            "dock_app_menu",
            Middle,
            dock,
            L::Pin,
            t!("Right-click menu on icons"),
            Some(t!("A right click on an app's icon in the dock opens rustyfiles' own menu: the app's name, pin to / remove from the dock, and close windows. The dock keeps its own list of pins; the Windows taskbar's pins are never written.")),
            Control::Switch(|s| s.dock_app_menu, |s, v| s.dock_app_menu = v),
        ),
        e(
            "dock-thin-maximized",
            "dock_thin_when_maximized",
            Middle,
            dock,
            L::PanelBottom,
            t!("Make the dock thin when a window is maximized"),
            Some(t!("While a window is maximized on the screen the middle island shrinks to the height of the side islands and the window gains that room; it grows back when the pointer comes near.")),
            Control::Switch(|s| s.dock_thin_when_maximized, |s, v| s.dock_thin_when_maximized = v),
        ),
        e(
            "dock-compact-when-thin",
            "dock_compact_when_thin",
            Middle,
            dock,
            L::PanelBottom,
            t!("Compact thin Dock when a window is maximized"),
            Some(t!("Narrow the middle island as the dock becomes thin, preserving the gaps between icons.")),
            Control::Switch(|s| s.dock_compact_when_thin, |s, v| s.dock_compact_when_thin = v),
        ),
        e(
            "dock-apps-where",
            "dock_apps_where",
            Middle,
            dock,
            L::AppWindow,
            t!("Which monitor shows which apps"),
            Some(t!("Every app on every monitor: each dock shows the pinned apps and every running app. On the monitor the window is on: pinned apps stay on every dock; a running app that is not pinned shows only on the dock of the monitor its window is on, and a pinned app's running mark shows only there. When a window moves to another monitor its app goes with it at the next change of the task list. It only changes anything with more than one monitor and \"Show the dock on every monitor\" on.")),
            Control::AppsWhere(|s| s.dock_apps_where, |s, v| s.dock_apps_where = v),
        ),
        e(
            "dock-hide-places",
            "dock_hide_places",
            Middle,
            dock,
            L::Trash,
            t!("Hide the Recycle Bin and Downloads"),
            Some(t!("The Recycle Bin and Downloads icons at the end of the middle island are not shown.")),
            Control::Switch(|s| s.dock_hide_places, |s, v| s.dock_hide_places = v),
        ),
        e(
            "dock-running-divider",
            "dock_running_divider",
            Middle,
            dock,
            L::Columns2,
            t!("Divider between pinned and running apps"),
            Some(t!("A line goes between the pinned apps and the running apps that are not pinned.")),
            Control::Switch(|s| s.dock_running_divider, |s, v| s.dock_running_divider = v),
        ),
        e(
            "dock-app-badges",
            "dock_app_badges",
            Middle,
            dock,
            L::Bell,
            // (English until the maintainer gives the Turkish)
            t!("Show the badges apps put on their taskbar buttons"),
            Some(t!("A chat's unread count, for example, shows on its icon in the dock. Needs the tray icons; an app that was already running shows its badge after it is restarted.")),
            Control::Switch(|s| s.dock_app_badges, |s, v| s.dock_app_badges = v),
        ),
        e(
            "dock-ignored-apps",
            "dock_ignored_apps",
            Middle,
            dock,
            L::EyeOff,
            // (the line under the title shows the list, and none while it is empty: the example is in the title)
            t!("Apps not shown in the dock (for example chrome.exe, Spotify)"),
            None,
            Control::Apps(|s| s.dock_ignored_apps.as_str(), |s, v| s.dock_ignored_apps = v),
        ),
        // ---- RIGHT ISLAND (SAĞ ADA)
        e(
            "dock-own-cc",
            "dock_own_control_centre",
            Right,
            dock,
            L::Volume2,
            t!("Use the rustyfiles control centre"),
            Some(t!("The dock's network and volume symbols open the rustyfiles panel instead of Windows' quick settings: sound, network, Bluetooth, now playing, brightness. When off, Windows' quick settings open.")),
            Control::Switch(|s| s.dock_own_control_centre, |s, v| s.dock_own_control_centre = v),
        ),
        e(
            "dock-volume-preview-sound",
            "dock_volume_preview_sound",
            Right,
            dock,
            L::Volume1,
            t!("Play a sound when the volume changes"),
            Some(t!("When the volume is changed in the control centre, Windows' default beep plays once at the new level.")),
            Control::Switch(|s| s.dock_volume_preview_sound, |s, v| s.dock_volume_preview_sound = v),
        ),
        e(
            "dock-own-cal",
            "dock_own_calendar",
            Right,
            dock,
            L::Calendar,
            t!("Use rustyfiles' calendar"),
            Some(t!("Clicking the clock in the dock opens rustyfiles' own panel instead of Windows' calendar: the month, a grid of days without week numbers, the time with seconds. When off, Windows' notification centre and calendar open.")),
            Control::Switch(|s| s.dock_own_calendar, |s, v| s.dock_own_calendar = v),
        ),
        e(
            "dock-calendar-url",
            "dock_calendar_url",
            Right,
            dock,
            L::CalendarDays,
            t!("Calendar address (iCal)"),
            None,
            Control::Calendar(|s| s.dock_calendar_url.as_str(), |s, v| s.dock_calendar_url = v),
        ),
        e(
            "dock-own-notif",
            "dock_own_notifications",
            Right,
            dock,
            L::Bell,
            t!("Use rustyfiles' notification panel"),
            Some(t!("Clicking the bell in the dock opens rustyfiles' own panel instead of Windows' notification centre: other apps' notifications grouped by app, and a small dot on the bell while there are notifications. When off, Windows' notification centre opens.")),
            Control::Switch(|s| s.dock_own_notifications, |s, v| s.dock_own_notifications = v),
        ),
        e(
            "dock-battery-level",
            "dock_battery_level",
            Right,
            dock,
            L::BatteryMedium,
            t!("Show the battery level"),
            Some(t!("The battery button shows the percentage under its symbol; it turns green while charging, orange when the battery runs low and red when it is nearly empty. Only on computers with a battery.")),
            Control::Switch(|s| s.dock_battery_level, |s, v| s.dock_battery_level = v),
        ),
        e(
            "dock-clock-seconds",
            "dock_clock_seconds",
            Right,
            dock,
            L::Clock,
            t!("Show seconds in the clock"),
            Some(t!("The Dock's clock shows the seconds too; it is then drawn again every second instead of once a minute.")),
            Control::Switch(|s| s.dock_clock_seconds, |s, v| s.dock_clock_seconds = v),
        ),
    ]
}

/// The entries of each section, in the order of the page; a section with no entry is not listed.
pub(crate) fn grouped(all: &[Entry]) -> Vec<(Section, Vec<Entry>)> {
    Section::ALL
        .iter()
        .map(|&sec| (sec, all.iter().copied().filter(|e| e.section == sec).collect::<Vec<_>>()))
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

/// The text under the weather city: the city, or what happens without one.
pub(crate) fn city_line(city: &str) -> String {
    let city = city.trim();
    if city.is_empty() { t!("Not set: no weather is shown").to_string() } else { city.to_string() }
}

// ---------------------------------------------------------------- the page

/// The page: the intro, then the sections. A control that needs the dock is drawn dimmed and inert, with a line that says why;
/// it is never left out, so it is found by the search and the user sees where it is. `size_slider` is the size row's slider, built by
/// the caller (it needs the app's focus handles); without one the row shows the value.
pub(crate) fn page(p: &Palette, s: &Settings, size_slider: Option<AnyElement>, side_card: Option<AnyElement>) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = vec![div().pb_1().text_sm().text_color(p.text_secondary).child(intro()).into_any_element()];
    let mut size_slider = size_slider;
    let mut side_card = side_card;
    for (sec, rows) in grouped(&entries()) {
        crate::settings_view::part_at(out.len(), sec.sub());
        out.push(section(p, sec.title_at(s.dock_position)));
        let mut rows = rows.into_iter().peekable();
        while let Some(e) = rows.next() {
            // the backdrop mode and "always one bar" are coupled (issue 984): draw them together inside one card
            if e.field == "dock_maximized_backdrop" && rows.peek().is_some_and(|next| next.field == "dock_backdrop_always") {
                let always = rows.next().unwrap();
                out.push(backdrop_card(p, s, &e, &always));
                continue;
            }
            let slider = if matches!(e.control, Control::Size(..)) { size_slider.take() } else { None };
            out.push(row(p, s, &e, slider));
            if e.field == "dock_size"
                && let Some(card) = side_card.take()
            {
                out.push(card);
            }
            // the parts the file holds off, in one line with its button, right under the one switch
            if e.field == "dock_enabled" {
                out.extend(held_off_card(p, s));
            }
            // the weather from the PC's position belongs with the weather city: its card (`dock/weather_card.rs`, a switch and Windows' own
            // permission, which an entry cannot show) follows that row directly instead of standing at the end of the page
            if e.field == "dock_weather_city" {
                out.extend(crate::dock::weather_card::cards(p, s));
            }
            // what our control centre shows: a list too, so a card of its own (`dock/cc_card.rs`) right under the switch that chooses
            // our control centre; inert while the Dock is off or Windows' own quick settings are chosen
            if e.field == "dock_own_control_centre" {
                let live = Needs::DockOn.met(s) && s.dock_own_control_centre;
                out.push(crate::dock::cc_card::card(p, s, live).into_any_element());
            }
            // the right island's own buttons, their order and which are shown: a list, so a card of its own (`dock/status_card.rs`) at
            // the end of the right island's section; dimmed and inert with its line while the Dock is off, like the entries
            if e.field == "dock_clock_seconds" {
                let live = Needs::DockOn.met(s);
                out.push(crate::dock::status_card::card(p, s, live).when(!live, |d| d.child(note_line(p, Needs::DockOn.reason(), false))).into_any_element());
            }
        }
    }
    out
}

/// The maximized-backdrop dropdown and its "always one bar" switch inside one card so the two coupled settings stay visually paired;
/// both `card_body` and `sub` note their texts for Settings search.
fn backdrop_card(p: &Palette, s: &Settings, backdrop: &Entry, always: &Entry) -> AnyElement {
    let live = backdrop.state(s) == RowState::Live && always.state(s) == RowState::Live;
    let backdrop_ctrl = if live { live_control(p, s, backdrop) } else { inert_control(p, s, backdrop) };
    let always_ctrl = if live { sw(always.id, p, s.dock_backdrop_always, Settings::set_dock_backdrop_always) } else { inert_control(p, s, always) };
    let top = card_body(p, backdrop.icon, backdrop.title.into(), backdrop.desc.map(Into::into), Some(backdrop_ctrl));
    let bottom = sub(p, always.title, always.desc, always_ctrl);
    let inner = v_flex().child(top).child(div().h(px(1.)).bg(p.divider)).child(bottom);
    shell(p)
        .child(if live { inner } else { inner.opacity(0.55) })
        .when(!live, |d| d.child(note_line(p, backdrop.needs.reason(), false)))
        .into_any_element()
}

fn row(p: &Palette, s: &Settings, e: &Entry, slider: Option<AnyElement>) -> AnyElement {
    let state = e.state(s);
    let desc: Option<String> = match e.control {
        Control::City(get, _) => Some(city_line(get(s))),
        Control::Apps(get, _) => Some(get(s).trim().to_string()).filter(|v| !v.is_empty()),
        Control::Calendar(get, _) => Some(if get(s).trim().is_empty() { t!("Not set: no events in the calendar") } else { t!("Set: its events are in the clock's panel") }.to_string()),
        _ => e.desc.map(str::to_string),
    };
    let is_size = matches!(e.control, Control::Size(..));
    let control = match slider {
        Some(slider) if is_size && state != RowState::Inert => slider,
        // (the size row without its slider, as in a test, shows the value)
        _ if state == RowState::Inert || is_size => inert_control(p, s, e),
        _ => live_control(p, s, e),
    };
    // (the card notes its title and description for the Settings search, usable or not)
    let body = card_body(p, e.icon, e.title.into(), desc.map(Into::into), Some(control));
    // (the opacity is the card's own: it reaches the icon, the texts and the control)
    let body = if state == RowState::Inert { body.opacity(0.55) } else { body };
    shell(p)
        .child(body)
        // (tokume_, Discord 2026-12-07: switched on to make a 4K screen's dock bigger, which is the size slider's job)
        .when(e.id == "dock-side-tall", |d| d.child(note_line(p, t!("To make the whole Dock bigger, use Dock size."), false)))
        .when(state == RowState::Inert, |d| d.child(note_line(p, e.needs.reason(), false)))
        // under the one switch: what the risky parts do and how they end, then a part that could not start (the others go on)
        // (the two long notes wait behind "How it works": always open, they made the first card three paragraphs long, the user,
        // 2026-12-06. A part that could not start is always shown.)
        .when(e.field == "dock_enabled", |d| {
            let faults = if s.dock_enabled { parts::failure_lines(&parts_status::cached()) } else { Vec::new() };
            let open = HOW_OPEN.load(std::sync::atomic::Ordering::Relaxed);
            d.child(
                h_flex()
                    .id("dock-how")
                    .ml(px(50.))
                    .mb_3()
                    .gap_1()
                    .items_center()
                    .text_xs()
                    .text_color(p.accent)
                    .cursor_pointer()
                    .child(t!("How it works"))
                    .child(Icon::new(if open { L::ChevronUp } else { L::ChevronDown }).size(px(12.)))
                    .on_click(|_, window, _| {
                        HOW_OPEN.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
                        window.refresh();
                    }),
            )
            .when(open, |d| d.child(note_line(p, parts::keyboard_warning(), false)).child(note_line(p, parts::taskbar_warning(), false)))
            .children(faults.into_iter().map(|line| note_line(p, line, true)))
        })
        .into_any_element()
}

/// The card with the one line that names the parts the file holds off and the button that clears them (`None`: it holds none, or the
/// switch is off). Plain elements that note nothing for the search: the switch above it is what the search finds.
fn held_off_card(p: &Palette, s: &Settings) -> Option<AnyElement> {
    let line = parts::held_off_line(s)?;
    Some(
        shell(p)
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .gap_4()
                    .items_center()
                    .child(div().flex_1().min_w_0().text_sm().text_color(p.text_secondary).child(line))
                    .child(button("dock-parts-all-on", p, parts::clear_button(), |_, cx| settings::update(cx, parts::clear_overrides))),
            )
            .into_any_element(),
    )
}

/// A small line under a card's text (aligned with it: past the icon).
/// Whether the Dock switch's "How it works" notes are open (closed at every start).
static HOW_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn note_line(p: &Palette, text: impl Into<SharedString>, warning: bool) -> Div {
    div().pl(px(50.)).pr_4().pb_3().text_xs().text_color(if warning { p.danger } else { p.text_secondary }).child(text.into())
}

fn apps_where_choices() -> Vec<(DockAppsWhere, String)> {
    vec![(DockAppsWhere::All, t!("Every app on every monitor").into()), (DockAppsWhere::Window, t!("On the monitor the window is on").into()), (DockAppsWhere::Main, t!("All on the main screen, each window's on the others").into())]
}

fn search_choices() -> Vec<(crate::settings::DockSearch, String)> {
    use crate::settings::DockSearch;
    vec![(DockSearch::Field, t!("Search box").into()), (DockSearch::Icon, t!("Icon only").into()), (DockSearch::Hidden, t!("Hide").into())]
}

/// In tenths of a second (`Settings::dock_autohide_delay`).
fn autohide_delay_choices() -> Vec<(u8, String)> {
    vec![(0, t!("At once").into()), (3, "300 ms".into()), (6, "600 ms".into()), (9, "900 ms".into()), (15, "1500 ms".into())]
}

fn preview_choices() -> Vec<(u8, String)> {
    vec![(80, t!("Small").into()), (100, t!("Medium").into()), (130, t!("Large").into()), (160, t!("Extra large").into())]
}

fn radius_choices() -> Vec<(u8, String)> {
    vec![(0, t!("Square").into()), (8, t!("Slightly rounded").into()), (16, t!("Rounded").into()), (24, t!("Default").into()), (32, t!("Very rounded").into())]
}

fn magnify_choices() -> Vec<(DockMagnify, String)> {
    vec![(DockMagnify::Off, t!("Off").into()), (DockMagnify::Subtle, t!("Subtle").into()), (DockMagnify::Full, t!("Full").into())]
}

fn maximized_backdrop_choices() -> Vec<(DockMaximizedBackdrop, String)> {
    vec![
        (DockMaximizedBackdrop::Off, t!("Off").into()),
        (DockMaximizedBackdrop::MergeBar, t!("Merged glass bar").into()),
        (DockMaximizedBackdrop::Blur, t!("Blur (Acrylic)").into()),
        (DockMaximizedBackdrop::Solid, t!("Solid bar").into()),
    ]
}

/// The working control of an entry.
fn live_control(p: &Palette, s: &Settings, e: &Entry) -> AnyElement {
    match e.control {
        Control::Switch(get, set) => {
            let set: fn(&mut Settings, bool) = if e.field == "dock_backdrop_always" { Settings::set_dock_backdrop_always } else { set };
            sw(e.id, p, get(s), set)
        }
        // (the slider is built by `dock::size_slider` and handed to `page`; with none the row shows the value)
        Control::Size(..) => inert_control(p, s, e),
        Control::Magnify(get, set) => dropdown(e.id, p, get(s), magnify_choices(), set),
        Control::MaximizedBackdrop(get, _) => {
            let always = s.dock_backdrop_always;
            dropdown_with_disabled(
                e.id,
                p,
                get(s),
                maximized_backdrop_choices(),
                move |v| !v.allowed_when_always(always),
                Settings::set_dock_maximized_backdrop,
            )
        }
        Control::Pick(get, set, choices) => dropdown(e.id, p, get(s), choices(), set),
        Control::AppsWhere(get, set) => dropdown(e.id, p, get(s), apps_where_choices(), set),
        Control::Search(get, set) => dropdown(e.id, p, get(s), search_choices(), set),
        Control::City(get, set) => text_editor(
            e.id,
            p,
            get(s),
            set,
            "dock-city-clear",
            t!("Weather city"),
            Some(t!("The temperature is shown in the dock's left island (Open-Meteo). Left empty, no weather is shown and no network request is made.").to_string()),
            t!("City name, for example: Erzincan").to_string(),
        ),
        // (the window is titled with the row's own title, which holds the example: the list needs no text of its own)
        Control::Apps(get, set) => text_editor(e.id, p, get(s), set, "dock-ignored-apps-clear", e.title, None, "chrome.exe, Spotify".to_string()),
        Control::Calendar(get, set) => text_editor(
            e.id,
            p,
            get(s),
            set,
            "dock-calendar-clear",
            e.title,
            Some(t!("In Google Calendar: the calendar's settings › \"Secret address in iCal format\". Outlook's and Apple's published calendar links work too. The events are only read, nothing is signed in to, and the address stays on this PC.").to_string()),
            "https://calendar.google.com/calendar/ical/…/basic.ics".to_string(),
        ),
    }
}

/// A text setting asked for in a window of its own: the button opens the window with the current text, "Kaydet" writes the text
/// through `set`, and "Temizle" (shown while there is a text) empties the setting. `clear_id` is the clear button's element id.
#[allow(clippy::too_many_arguments)]
fn text_editor(
    id: &'static str,
    p: &Palette,
    current: &str,
    set: fn(&mut Settings, String),
    clear_id: &'static str,
    title: &'static str,
    message: Option<String>,
    hint: String,
) -> AnyElement {
    let current = current.trim().to_string();
    h_flex()
        .gap_2()
        .child(button(id, p, t!("Change…"), {
            let current = current.clone();
            move |window, cx| {
                let ok = crate::prompt::Button::new(t!("Save"), crate::prompt::Kind::Primary, move |text, _, cx| {
                    let text = text.unwrap_or_default().trim().to_string();
                    settings::update(cx, |s| set(s, text));
                    Ok(())
                });
                crate::prompt::show(title, message.clone(), Some((current.clone(), hint.clone())), vec![ok, crate::prompt::Button::cancel()], window, cx);
            }
        }))
        .children((!current.is_empty()).then(|| button(clear_id, p, t!("Clear"), move |_, cx| settings::update(cx, |s| set(s, String::new())))))
        .into_any_element()
}

/// What stands where the control would be while the dock is off: the current value, with nothing to click.
fn inert_control(p: &Palette, s: &Settings, e: &Entry) -> AnyElement {
    let label = |text: String| {
        div().h(px(32.)).px_3().flex().items_center().rounded(crate::theme::RADIUS_SM).border_1().border_color(p.border).text_sm().child(text).into_any_element()
    };
    match e.control {
        // over glass the same liquid switch as the live ones (a click does nothing); the card around it is dimmed
        Control::Switch(get, _) if p.liquid => switch(e.id, p, get(s), |_, _| {}),
        Control::Switch(get, _) => {
            let on = get(s);
            h_flex()
                .gap_3()
                .items_center()
                .child(div().text_sm().text_color(p.text_secondary).child(if on { t!("On") } else { t!("Off") }))
                .child(
                    h_flex()
                        .w(px(40.))
                        .h(px(20.))
                        .px(px(3.))
                        .items_center()
                        .rounded_full()
                        .border_1()
                        .border_color(p.text_secondary)
                        .when(on, |d| d.justify_end())
                        .child(div().size(px(12.)).rounded_full().bg(p.text_secondary)),
                )
                .into_any_element()
        }
        Control::Size(get, _) => label(get(s).percent_text(crate::i18n::is_tr())),
        Control::Magnify(get, _) => label(magnify_choices().into_iter().find(|(v, _)| *v == get(s)).map(|(_, l)| l).unwrap_or_default()),
        Control::MaximizedBackdrop(get, _) => label(maximized_backdrop_choices().into_iter().find(|(v, _)| *v == get(s)).map(|(_, l)| l).unwrap_or_default()),
        Control::Pick(get, _, choices) => label(choices().into_iter().find(|(v, _)| *v == get(s)).map(|(_, l)| l).unwrap_or_else(|| get(s).to_string())),
        Control::AppsWhere(get, _) => label(apps_where_choices().into_iter().find(|(v, _)| *v == get(s)).map(|(_, l)| l).unwrap_or_default()),
        Control::Search(get, _) => label(search_choices().into_iter().find(|(v, _)| *v == get(s)).map(|(_, l)| l).unwrap_or_default()),
        Control::City(..) | Control::Apps(..) | Control::Calendar(..) => v_flex().into_any_element(),
    }
}

/// For tests that compare texts: the interface language is one process-wide value and one test of `i18n` switches it for a few
/// milliseconds, so a test that reads the Turkish keys runs its body again when the language was not Turkish all the way through.
#[cfg(test)]
pub(crate) fn while_turkish(body: impl Fn()) {
    for _ in 0..400 {
        if crate::i18n::is_tr() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&body));
            if crate::i18n::is_tr() {
                if let Err(e) = result {
                    std::panic::resume_unwind(e);
                }
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the interface language did not settle on Turkish");
}


#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    // (not `super::*`: the glob of gpui_kit up there brings a `test` of its own that would shadow `#[test]`)
    use super::{Control, Entry, Needs, RowState, Section, all_entries, apps_where_choices, city_line, entries, grouped, intro, magnify_choices, maximized_backdrop_choices, page, search_choices, while_turkish};
    use crate::dock::parts::{self, Part};
    use crate::dock::size_pref::DockSizePref;
    use crate::settings::Settings;
    use crate::theme::Palette;

    #[test]
    fn ids_and_fields_are_unique() {
        let all = all_entries();
        let ids: HashSet<_> = all.iter().map(|e| e.id).collect();
        let fields: HashSet<_> = all.iter().map(|e| e.field).collect();
        assert_eq!(ids.len(), all.len(), "an element id is used twice");
        assert_eq!(fields.len(), all.len(), "a setting is on the page twice");
    }

    /// The `dock_*` fields the settings struct has (and the `shell_*` ones that are not the five parts' overrides), read from its source,
    /// so a setting added later without a place on the page fails here instead of being lost again.
    fn struct_fields() -> HashSet<String> {
        let overrides: Vec<&str> = Part::ALL.iter().map(|p| p.field()).collect();
        include_str!("settings.rs")
            .lines()
            .filter_map(|l| {
                let rest = l.trim_start().strip_prefix("pub ")?;
                let name = rest.split(':').next()?.trim();
                // (`shell_submenu` is the context menu's "Show more options" switch, nothing to do with the shell host)
                // (the five parts' own values are overrides in the file: no switch on any page, the one switch brings them: `dock/parts.rs`)
                // (`dock_one_switch` is the marker that the one switch's migration ran: written by the program, never shown: `settings.rs`)
                // (`dock_weather_location` is on this page too, drawn by a card of its own right after the weather city's row: `dock/weather_card.rs`,
                // added by `page` above; it shows Windows' own permission, which an entry cannot)
                // (`dock_status_order` and `dock_status_hidden` are on this page too: the list of the right island's own buttons, a card of
                // its own at the end of the right island's section, `dock/status_card.rs`, added by `page` above)
                // (`dock_cc_hidden` is on this page too: what our control centre shows, a card of its own: `dock/cc_card.rs`)
                // (`dock_side_same`, `dock_side_size` live in the side-islands size card right under `dock_size`: `dock/side_card.rs`)
                let own_cards = ["dock_weather_location", "dock_status_order", "dock_status_hidden", "dock_cc_hidden", "dock_side_same", "dock_side_size"];
                let ours = (name.starts_with("dock_") || name.starts_with("shell_")) && name != "shell_submenu" && !overrides.contains(&name) && !own_cards.contains(&name) && name != "dock_one_switch";
                (ours && rest.contains(':') && !rest.contains('(')).then(|| name.to_string())
            })
            .collect()
    }

    #[test]
    fn every_dock_setting_is_on_the_page_and_nothing_else() {
        let on_page: HashSet<String> = all_entries().iter().map(|e| e.field.to_string()).collect();
        let in_struct = struct_fields();
        assert!(in_struct.len() >= 12, "the source scan found too little: {in_struct:?}");
        let missing: Vec<_> = in_struct.difference(&on_page).collect();
        let unknown: Vec<_> = on_page.difference(&in_struct).collect();
        assert!(missing.is_empty(), "settings with no place on the Dock page: {missing:?}");
        assert!(unknown.is_empty(), "entries for a setting that does not exist: {unknown:?}");
    }

    #[test]
    fn the_hypertask_switch_is_shown_only_with_add_ons() {
        assert!(all_entries().iter().any(|e| e.field == "dock_hypertask"));
        assert_eq!(entries().iter().any(|e| e.field == "dock_hypertask"), crate::addons::ENABLED);
    }

    #[test]
    fn the_parts_have_no_switch_on_any_page_only_the_one_switch_does() {
        let on_page: HashSet<&str> = entries().iter().map(|e| e.field).collect();
        for p in Part::ALL {
            assert!(!on_page.contains(p.field()), "{p:?} must not have a switch of its own any more");
        }
        // the one exception is on the Masaüstü page: Windows' own desktop can be kept (`dock/parts.rs`)
        let on_desktop_page: Vec<&str> = crate::desktop_page::entries().iter().map(|e| e.field).filter(|f| Part::ALL.iter().any(|p| p.field() == *f)).collect();
        assert_eq!(on_desktop_page, ["shell_desktop_cover"]);
        assert!(on_page.contains("dock_enabled"));
    }

    #[test]
    fn no_other_page_draws_a_dock_setting_or_a_part() {
        // the old block lived in settings_view.rs; nothing of it may come back there (or be drawn a second time)
        let other = include_str!("settings_view.rs");
        for e in entries() {
            assert!(!uses_field(other, e.field), "settings_view.rs still uses {}", e.field);
        }
        for p in Part::ALL {
            assert!(!uses_field(other, p.field()), "settings_view.rs still uses {}", p.field());
            // (the Masaüstü page has the one exception, the desktop's own switch)
            assert!(p == Part::Desktop || !uses_field(include_str!("desktop_page.rs"), p.field()), "desktop_page.rs still uses {}", p.field());
        }
    }

    /// Whether `src` reads or writes `.field` on any binding (`s.`, `st.`, `settings.`, `cx.global::<Settings>().`), not a longer name
    /// that only starts with it.
    fn uses_field(src: &str, field: &str) -> bool {
        let needle = format!(".{field}");
        src.match_indices(&needle).any(|(at, _)| !src[at + needle.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    }

    #[test]
    fn the_field_scan_sees_any_binding_name_and_not_longer_names() {
        assert!(uses_field("let on = s.dock_size;", "dock_size"));
        assert!(uses_field("if settings.dock_size == x {}", "dock_size"));
        assert!(uses_field("st.shell_win_key=true", "shell_win_key"));
        assert!(uses_field("cx.global::<Settings>().dock_reserve.clone()", "dock_reserve"));
        assert!(!uses_field("let on = s.dock_size_extra;", "dock_size"));
        assert!(!uses_field("dock_size without a dot", "dock_size"));
        assert!(!uses_field("s.dock_enabled_x + s.hdock_enabled", "dock_enabled"));
    }

    #[test]
    fn every_section_has_entries_and_follows_the_order() {
        let g = grouped(&all_entries());
        let secs: Vec<Section> = g.iter().map(|(s, _)| *s).collect();
        assert_eq!(secs, Section::ALL.to_vec(), "an empty section would be a heading with nothing under it");
        // the sections hold what the page promises
        let ids = |sec: Section| g.iter().find(|(s, _)| *s == sec).map(|(_, v)| v.iter().map(|e| e.field).collect::<Vec<_>>()).unwrap();
        assert_eq!(ids(Section::General), ["dock_enabled", "dock_reserve", "dock_maximized_backdrop", "dock_backdrop_always", "shell_taskbar_fully_hidden", "dock_position", "dock_size", "dock_side_tall", "dock_autohide", "dock_autohide_windows", "dock_autohide_delay", "dock_autohide_slide", "dock_opaque", "dock_adaptive_tone", "dock_performance", "dock_show_desktop", "dock_gap_menu", "dock_hypertask", "dock_tray_compact", "dock_pins_left", "dock_labels", "dock_tray_two_rows", "dock_all_monitors", "dock_magnify", "dock_lively", "dock_lock_icons", "dock_corner_radius", "dock_preview_size", "dock_scroll_volume", "dock_switcher_hover_selects", "dock_start_grow"]);
        assert_eq!(ids(Section::Left), ["dock_own_start", "dock_start_main_only", "dock_start_recommended", "dock_search", "dock_search_hypersearch", "dock_weather_city"]);
        assert_eq!(ids(Section::Middle), ["dock_hover_previews", "dock_preview_middle_close", "dock_app_menu", "dock_thin_when_maximized", "dock_compact_when_thin", "dock_apps_where", "dock_hide_places", "dock_running_divider", "dock_app_badges", "dock_ignored_apps"]);
        assert_eq!(ids(Section::Right), ["dock_own_control_centre", "dock_volume_preview_sound", "dock_own_calendar", "dock_calendar_url", "dock_own_notifications", "dock_battery_level", "dock_clock_seconds"]);
    }

    #[test]
    fn each_switch_reads_and_writes_its_own_field_only() {
        let switches: Vec<Entry> = entries().into_iter().filter(|e| matches!(e.control, Control::Switch(..))).collect();
        assert!(switches.len() >= 9);
        for (i, e) in switches.iter().enumerate() {
            let Control::Switch(get, set) = e.control else { unreachable!() };
            for start in [false, true] {
                // begin from a state where every switch has the same value, flip one, and only that one may differ
                let mut s = Settings::default();
                for o in &switches {
                    if let Control::Switch(_, set_o) = o.control {
                        set_o(&mut s, start);
                    }
                }
                set(&mut s, !start);
                for (j, o) in switches.iter().enumerate() {
                    let Control::Switch(get_o, _) = o.control else { unreachable!() };
                    assert_eq!(get_o(&s), if i == j { !start } else { start }, "{} was changed through {}", o.field, e.field);
                }
                assert_eq!(get(&s), !start);
            }
        }
    }

    #[test]
    fn a_switch_shows_the_value_the_default_settings_have() {
        let d = Settings::default();
        let get = |f: &str| match entries().into_iter().find(|e| e.field == f).unwrap().control {
            Control::Switch(g, _) => g(&d),
            _ => panic!("{f} is not a switch"),
        };
        assert!(!get("dock_enabled"), "experimental: off until asked for");
        assert!(get("dock_reserve"));
        // the parts come with the dock: their own values default to true (and nothing runs while the dock is off)
        assert!(Part::ALL.iter().all(|p| p.own_value(&d)));
    }

    #[test]
    fn everything_but_the_dock_switch_needs_the_dock() {
        let off = Settings { dock_enabled: false, ..Default::default() };
        let on = Settings { dock_enabled: true, ..Default::default() };
        for e in entries() {
            if e.field == "dock_enabled" {
                assert_eq!(e.needs, Needs::Nothing);
                assert!(e.needs.met(&off), "the switch that starts the dock must work while the dock is off");
                assert_eq!(e.state(&off), RowState::Live);
            } else {
                assert_eq!(e.needs, Needs::DockOn, "{}", e.field);
                assert!(!e.needs.met(&off), "{} must not be usable while the dock is off", e.field);
                assert!(e.needs.met(&on));
                assert!(!e.needs.reason().is_empty());
                assert_eq!(e.state(&off), RowState::Inert, "{}", e.field);
            }
            assert_eq!(e.state(&on), RowState::Live, "{}", e.field);
        }
        assert!(Needs::Nothing.reason().is_empty());
    }

    /// Writes a control once with a value other than the current one.
    fn change_once(e: &Entry, s: &mut Settings) {
        match e.control {
            Control::Switch(get, set) => set(s, !get(s)),
            Control::Size(get, set) => set(s, DockSizePref::at_position((get(s).position() + 1) % (rf_win::dock::size_live::POSITIONS + 1))),
            Control::Magnify(get, set) => set(s, magnify_choices().into_iter().map(|(v, _)| v).find(|v| *v != get(s)).unwrap()),
            Control::MaximizedBackdrop(get, set) => set(s, maximized_backdrop_choices().into_iter().map(|(v, _)| v).find(|v| *v != get(s)).unwrap()),
            Control::Pick(get, set, choices) => set(s, choices().into_iter().map(|(v, _)| v).find(|v| *v != get(s)).unwrap()),
            Control::AppsWhere(get, set) => set(s, apps_where_choices().into_iter().map(|(v, _)| v).find(|v| *v != get(s)).unwrap()),
            Control::Search(get, set) => set(s, search_choices().into_iter().map(|(v, _)| v).find(|v| *v != get(s)).unwrap()),
            Control::City(get, set) => {
                assert_ne!(get(s), "Erzincan");
                set(s, "Erzincan".to_string());
            }
            Control::Apps(get, set) => {
                assert_ne!(get(s), "chrome.exe");
                set(s, "chrome.exe".to_string());
            }
            Control::Calendar(get, set) => {
                assert_ne!(get(s), "https://example.com/c.ics");
                set(s, "https://example.com/c.ics".to_string());
            }
        }
    }

    /// Every control written once, and the JSON of the settings before and after: exactly the entry's own field may differ. This ties
    /// a dropdown's or the city's closure to its entry, which the switches' test above cannot.
    #[test]
    fn every_control_changes_its_own_field_and_no_other() {
        let before = serde_json::to_value(Settings::default()).unwrap();
        let before = before.as_object().unwrap();
        for e in entries() {
            let mut s = Settings::default();
            change_once(&e, &mut s);
            let after = serde_json::to_value(&s).unwrap();
            let after = after.as_object().unwrap();
            let all: HashSet<&String> = before.keys().chain(after.keys()).collect();
            let changed: Vec<&String> = all.into_iter().filter(|k| before.get(*k) != after.get(*k)).collect();
            assert_eq!(changed.len(), 1, "{} changed {changed:?}", e.field);
            assert_eq!(changed[0], e.field, "the control of {} changed {}", e.field, changed[0]);
        }
    }

    #[test]
    fn the_dock_switch_has_its_texts_and_every_text_has_its_english_pair() {
        while_turkish(|| {
            let en: HashSet<String> = crate::i18n_en::EN.iter().map(|(k, _)| crate::i18n::renamed(k).into_owned()).collect();
            let has = |text: &str| en.contains(text);
            for e in entries() {
                if e.field == "dock_enabled" {
                    assert_eq!(e.title, parts::switch_title());
                    assert_eq!(e.desc, Some(parts::switch_description()));
                }
                assert!(has(e.title), "no English for the title of {}", e.field);
                assert!(e.desc.is_none_or(has), "no English for the description of {}", e.field);
            }
            for sec in Section::ALL {
                assert!(has(sec.title()), "{sec:?}");
                assert!(has(sec.title_at(crate::settings::DockPosition::Right)), "{sec:?}");
            }
            for text in [intro(), Needs::DockOn.reason()] {
                assert!(has(text), "{text}");
            }
            for (_, l) in magnify_choices() {
                assert!(has(&l), "{l}");
            }
            for (_, l) in maximized_backdrop_choices() {
                assert!(has(&l), "{l}");
            }
            for (_, l) in apps_where_choices() {
                assert!(has(&l), "{l}");
            }
        });
    }

    #[test]
    fn the_switch_says_what_it_does_in_a_few_short_lines_with_the_old_names_in_them() {
        while_turkish(|| {
            let desc = entries().into_iter().find(|e| e.field == "dock_enabled").unwrap().desc.unwrap();
            assert!(desc.lines().count() >= 4);
            for word in ["Başlat", "arama", "denetim merkezi", "masaüstü", "tepsi simgeleri", "görev çubuğu", "Windows tuşu", "Alt+Tab"] {
                assert!(desc.contains(word), "the description lacks `{word}`");
            }
        });
    }

    /// The ignored apps row once shared the weather city's control, so its button opened the window "Hava durumu şehri" and its line
    /// said that no weather is shown.
    #[test]
    fn the_ignored_apps_row_has_a_control_of_its_own_and_not_the_weather_cities() {
        let all = entries();
        let apps = all.iter().find(|e| e.field == "dock_ignored_apps").expect("the ignored apps row");
        assert!(matches!(apps.control, Control::Apps(..)), "the row must not use the weather city's control");
        let city = all.iter().find(|e| e.field == "dock_weather_city").expect("the weather city row");
        assert!(matches!(city.control, Control::City(..)));
    }

    #[test]
    fn every_entry_has_texts_and_the_city_line_is_made_from_the_city() {
        while_turkish(|| {
            for e in entries() {
                assert!(!e.title.is_empty(), "{}", e.field);
                assert!(e.desc.is_some_and(|d| !d.is_empty()) || matches!(e.control, Control::City(..) | Control::Apps(..) | Control::Calendar(..)), "{} has no description", e.field);
                assert!(!e.id.is_empty());
            }
            assert!(!intro().is_empty());
            assert_eq!(city_line("  Erzincan "), "Erzincan");
            assert!(!city_line("   ").is_empty() && city_line("   ") != "   ");
        });
    }

    #[test]
    fn backdrop_dropdown_and_always_switch_share_one_card() {
        let all = entries();
        let at = all.iter().position(|e| e.field == "dock_maximized_backdrop").expect("backdrop entry");
        let next = all.get(at + 1).expect("entry after backdrop");
        assert_eq!(next.field, "dock_backdrop_always", "always switch must follow backdrop dropdown");
        assert_eq!(all[at].section, next.section, "paired entries must be in the same section");
        let p = Palette::light();
        let s = Settings { dock_enabled: true, ..Default::default() };
        let sections = grouped(&all).len();
        let extras = usize::from(parts::held_off_line(&s).is_some()) + crate::dock::weather_card::cards(&p, &s).len() + 2;
        let ungrouped = 1 + sections + all.len() + extras;
        assert_eq!(page(&p, &s, None, None).len(), ungrouped - 1, "dock_maximized_backdrop and dock_backdrop_always must share one card");
        let off = Settings { dock_enabled: false, ..Default::default() };
        let off_extras = usize::from(parts::held_off_line(&off).is_some()) + crate::dock::weather_card::cards(&p, &off).len() + 2;
        assert_eq!(page(&p, &off, None, None).len(), 1 + sections + all.len() + off_extras - 1);
    }
}
