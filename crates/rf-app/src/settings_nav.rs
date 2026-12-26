//! Where a setting lives in Settings: twelve categories in the list on the left, each with its sub-pages (Windows 11's Settings: a
//! category is a list of cards, a card opens a sub-page, a path on top). Pure data and the rules on it; `settings_view` draws it.
//!
//! WHY (2026-12-07): seventeen flat pages of about 290 settings, five of them very long. People looked for a setting where it was
//! not: Create shortcut under the context menu while its switch "every command" was under General (Discord, Dugl: "There're so many
//! settings I sometimes get lost"), "Side islands as tall as the Dock" switched on to make the dock bigger on 4K, where "Dock size"
//! was meant (Discord, tokume_). Design: notes/design/2026-12-07-ayarlar-alt-sayfalar.md.
//!
//! The names are the Turkish source texts, translated where they are drawn (`crate::i18n::t`), as the old page list was.

use gpui_kit::assets::IconName as L;

use crate::settings_view::Page;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cat {
    General,
    Appearance,
    Tabs,
    Files,
    ContextMenu,
    Input,
    Search,
    Shell,
    Look,
    Addons,
    Advanced,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sub {
    GeneralLanguage,
    GeneralStartup,
    GeneralOps,
    GeneralBackup,
    AppearanceTheme,
    AppearanceWindow,
    AppearanceBars,
    AppearanceSidebar,
    AppearanceHome,
    Tabs,
    TwinPane,
    FilesView,
    FilesLayout,
    FilesBehaviour,
    FilesDelete,
    FilesCopy,
    FilesArchives,
    FilesSizes,
    FilesPreview,
    Tags,
    Aliases,
    FileTypes,
    ContextMenu,
    Shortcuts,
    Scrolling,
    HyperSearch,
    FileSearch,
    DockGeneral,
    DockLeft,
    DockMiddle,
    DockRight,
    Desktop,
    Integration,
    LookWindow,
    LookContent,
    LookTypes,
    Addons,
    Ferry,
    Organizer,
    Performance,
    Admin,
    Developer,
    Diagnostics,
    Speed,
    About,
}

/// The categories, in the order of the list: icon and name.
pub const CATS: [(Cat, L, &str); 12] = [
    (Cat::General, L::Settings, "General"),
    (Cat::Appearance, L::Palette, "Appearance"),
    (Cat::Tabs, L::PanelTop, "Tabs"),
    (Cat::Files, L::Folder, "Files"),
    (Cat::ContextMenu, L::Menu, "Context menu"),
    (Cat::Input, L::Keyboard, "Keyboard and mouse"),
    (Cat::Search, L::Search, "Search #2"),
    (Cat::Shell, L::PanelBottom, "Dock and shell"),
    (Cat::Look, L::Eye, "DirectLook"),
    (Cat::Addons, L::Package, "Add-ons"),
    (Cat::Advanced, L::Wrench, "Advanced"),
    (Cat::About, L::Info, "About"),
];

/// A sub-page: its card in the category (icon, name, one line on what is in it). `ready`: it has its settings already (the pages
/// are split one by one; a sub-page that is not ready yet is not listed).
#[derive(Debug)]
pub struct SubInfo {
    pub sub: Sub,
    pub cat: Cat,
    pub icon: L,
    pub name: &'static str,
    pub blurb: &'static str,
    pub ready: bool,
}

impl SubInfo {
    /// The page's name as shown: the Dock's island pages are "top" and "bottom" with the Dock on the right edge of the screen
    /// (discussion 1594: "Dock: left island" named the island at the top). Turkish source text, translated where it is drawn.
    pub fn shown_name(&self) -> &'static str {
        match (self.sub, crate::settings::dock_on_right()) {
            (Sub::DockLeft, true) => "Dock: top island",
            (Sub::DockRight, true) => "Dock: bottom island",
            _ => self.name,
        }
    }
}

const fn s(sub: Sub, cat: Cat, icon: L, name: &'static str, blurb: &'static str, ready: bool) -> SubInfo {
    SubInfo { sub, cat, icon, name, blurb, ready }
}

/// The Start page's line under its name (on Linux it is the sign-in that starts the app).
const START_BLURB: &str = if cfg!(windows) {
    "What opens at start, starting with Windows, running in the background"
} else {
    "What opens at start, starting when you sign in, running in the background"
};

/// Every sub-page, in the order of its category's cards.
pub static SUBS: [SubInfo; 45] = [
    s(Sub::GeneralLanguage, Cat::General, L::Languages, "Language and region", "The interface's language, date and size format", true),
    s(Sub::GeneralStartup, Cat::General, L::Power, "Start", START_BLURB, true),
    s(Sub::GeneralOps, Cat::General, L::ListChecks, "Operations and notifications", "Copy progress, a notification and a sound when done", true),
    s(Sub::GeneralBackup, Cat::General, L::Archive, "Back up settings", "Exporting and importing settings, the settings file", true),
    s(Sub::AppearanceTheme, Cat::Appearance, L::Palette, "Theme and colours", "Light and dark theme, background, icon theme, font", true),
    s(Sub::AppearanceWindow, Cat::Appearance, L::AppWindow, "Window", "Animations, menus, the File Explorer look, status bar", true),
    s(Sub::AppearanceBars, Cat::Appearance, L::PanelTop, "Toolbar and address bar", "The toolbar's buttons and their order, the address bar", true),
    s(Sub::AppearanceSidebar, Cat::Appearance, L::PanelLeft, "Sidebar", "Sections, drives, folder tree, row density", true),
    s(Sub::AppearanceHome, Cat::Appearance, L::House, "Home #2", "The sections of Home", true),
    s(Sub::Tabs, Cat::Tabs, L::PanelTop, "Tabs", "New tab, closing the last tab, how tabs look", true),
    s(Sub::TwinPane, Cat::Tabs, L::Columns2, "Dual pane #2", "Two panes, their direction and what closing one does", true),
    s(Sub::FilesView, Cat::Files, L::Folder, "Display", "Hidden items, extensions, thumbnails", true),
    s(Sub::FilesLayout, Cat::Files, L::LayoutGrid, "Layout and sorting", "Default layout, sorting, grouping, columns", true),
    s(Sub::FilesBehaviour, Cat::Files, L::MousePointerClick, "Behaviour", "Single click, typing in a folder, selecting", true),
    s(Sub::FilesDelete, Cat::Files, L::Trash, "Deleting and renaming", "Delete confirmation, Recycle Bin, renaming", true),
    s(Sub::FilesCopy, Cat::Files, L::Copy, "Copying and moving", "Drag and drop, copy speed and verification", true),
    s(Sub::FilesArchives, Cat::Files, L::FileArchive, "Archives", "Opening archives, compressing and extracting", true),
    s(Sub::FilesSizes, Cat::Files, L::HardDrive, "Folder sizes", "Folders' total size, network drives, Everything", true),
    s(Sub::FilesPreview, Cat::Files, L::PanelRight, "Preview pane", "Where it is and what it shows", true),
    s(Sub::Tags, Cat::Files, L::Tag, "Tags", "The tags' names and colours", true),
    s(Sub::Aliases, Cat::Files, L::Bookmark, "Aliases", "Short names for folders", true),
    s(Sub::FileTypes, Cat::Files, L::FileType, "File types", "Which program opens which file", true),
    s(Sub::ContextMenu, Cat::ContextMenu, L::Menu, "Context menu", "The menu's commands and how it behaves", true),
    s(Sub::Shortcuts, Cat::Input, L::Keyboard, "Shortcuts", "Keyboard shortcuts, the command palette", true),
    s(Sub::Scrolling, Cat::Input, L::Mouse, "Scrolling and mouse", "Smooth scrolling", true),
    s(Sub::HyperSearch, Cat::Search, L::Search, "HyperSearch", "Search from anywhere: its shortcut, web search, bookmarks", true),
    s(Sub::FileSearch, Cat::Search, L::FileSearch, "File search and index", "Searching in folders, the fast search index", true),
    s(Sub::DockGeneral, Cat::Shell, L::PanelBottom, "Dock", "Turning the Dock on, its size, position, hiding, look", cfg!(windows)),
    s(Sub::DockLeft, Cat::Shell, L::PanelLeft, "Dock: left island", "Start, search, weather", cfg!(windows)),
    s(Sub::DockMiddle, Cat::Shell, L::LayoutGrid, "Dock: middle island", "Apps, previews, icons", cfg!(windows)),
    s(Sub::DockRight, Cat::Shell, L::PanelRight, "Dock: right island", "Tray, clock, calendar, notifications", cfg!(windows)),
    s(Sub::Desktop, Cat::Shell, L::Monitor, "Desktop", "The rustyfiles desktop and its icons", cfg!(windows)),
    s(Sub::Integration, Cat::Shell, L::AppWindow, "Windows integration #2", "Default file manager, Windows shell, Open / Save", cfg!(windows)),
    s(Sub::LookWindow, Cat::Look, L::Eye, "Window", "Turning DirectLook on, its window and behaviour", true),
    s(Sub::LookContent, Cat::Look, L::FileText, "Contains", "Picture background, videos, text", true),
    s(Sub::LookTypes, Cat::Look, L::FileType, "Files to preview", "Which files are previewed", true),
    s(Sub::Addons, Cat::Addons, L::Package, "Add-ons", "Installing and removing add-ons", true),
    s(Sub::Ferry, Cat::Addons, L::Send, "Ferry", "Sending files to devices nearby", true),
    s(Sub::Organizer, Cat::Addons, L::WandSparkles, "File organizer", "Tidying folders with rules", true),
    s(Sub::Performance, Cat::Advanced, L::Gauge, "Performance", "Rendering method, performance info", true),
    s(Sub::Admin, Cat::Advanced, L::ShieldCheck, "Administrator rights", "Features that need administrator rights", cfg!(windows)),
    s(Sub::Developer, Cat::Advanced, L::Code, "Developer", "Editor, Git status", true),
    s(Sub::Diagnostics, Cat::Advanced, L::FileText, "Diagnostics", "Log file, cache, scripts", true),
    s(Sub::Speed, Cat::Advanced, L::Gauge, "Speed test", "Measuring rustyfiles' speed on this PC", cfg!(windows)),
    s(Sub::About, Cat::About, L::Info, "About", "Version, updates, licences", true),
];

pub fn info(sub: Sub) -> &'static SubInfo {
    SUBS.iter().find(|i| i.sub == sub).expect("every Sub is in SUBS")
}

/// The category a sub-page is in.
pub fn cat_of(sub: Sub) -> Cat {
    info(sub).cat
}

/// A category's sub-pages that are ready, in order.
pub fn subs(cat: Cat) -> Vec<&'static SubInfo> {
    SUBS.iter().filter(|i| i.cat == cat && i.ready).collect()
}

/// Where Settings stands: a category, and in it a sub-page or (`None`) the category's list of cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub cat: Cat,
    pub sub: Option<Sub>,
}

impl Place {
    pub fn sub(sub: Sub) -> Place {
        Place { cat: cat_of(sub), sub: Some(sub) }
    }
    pub fn cat(cat: Cat) -> Place {
        Place { cat, sub: None }
    }
}

/// One level up (Back in Settings): a sub-page to its category's list of cards; `None` at the top (a category's list, or the
/// one sub-page of a category that has no list).
pub fn up(place: Place) -> Option<Place> {
    place.sub.filter(|_| subs(place.cat).len() > 1).map(|_| Place::cat(place.cat))
}

/// The place the old flat page is drawn on while the pages are split (and what a caller that still names a `Page` opens).
pub fn from_old(page: Page) -> Place {
    Place::sub(match page {
        Page::General => Sub::GeneralLanguage,
        Page::Appearance => Sub::AppearanceTheme,
        Page::Dock => Sub::DockGeneral,
        Page::Desktop => Sub::Desktop,
        Page::Layout => Sub::FilesLayout,
        Page::Files => Sub::FilesView,
        Page::FileTypes => Sub::FileTypes,
        Page::Actions => Sub::Shortcuts,
        Page::Tags => Sub::Tags,
        Page::Look => Sub::LookWindow,
        Page::Ferry => Sub::Ferry,
        Page::Search => Sub::HyperSearch,
        Page::Addons => Sub::Addons,
        Page::Advanced => Sub::Performance,
        Page::Speed => Sub::Speed,
        Page::Organizer => Sub::Organizer,
        Page::About => Sub::About,
    })
}

/// The place `--settings=<name>` opens. The old page names keep opening what they opened (the dock's Settings button, DirectLook's,
/// the tray menu and links people keep); `category/sub` names reach any sub-page (`files/archives`).
pub fn place_from_arg(name: &str) -> Place {
    let name = name.trim().to_ascii_lowercase();
    if let Some((cat, sub)) = name.split_once('/') {
        if let Some(i) = SUBS.iter().find(|i| arg_of(i.sub) == sub && arg_of_cat(i.cat) == cat) {
            return Place::sub(i.sub);
        }
    }
    match name.as_str() {
        "speed" => Place::sub(Sub::Speed),
        "general" => Place::cat(Cat::General),
        "appearance" => Place::cat(Cat::Appearance),
        "dock" => Place::sub(Sub::DockGeneral),
        "filetypes" => Place::sub(Sub::FileTypes),
        "hypersearch" => Place::sub(Sub::HyperSearch),
        "advanced" => Place::cat(Cat::Advanced),
        "addons" => Place::sub(Sub::Addons),
        "about" => Place::sub(Sub::About),
        // (DirectLook's own "Settings": its page, as before the categories)
        "directlook" => Place::sub(Sub::LookWindow),
        // a category's own name: its list of cards; anything else is DirectLook's, what the argument was first made for
        other => CATS.iter().find(|c| arg_of_cat(c.0) == other).map_or(Place::sub(Sub::LookWindow), |c| Place::cat(c.0)),
    }
}

/// A category's name in `--settings=` arguments.
pub fn arg_of_cat(cat: Cat) -> &'static str {
    match cat {
        Cat::General => "general",
        Cat::Appearance => "appearance",
        Cat::Tabs => "tabs",
        Cat::Files => "files",
        Cat::ContextMenu => "contextmenu",
        Cat::Input => "input",
        Cat::Search => "search",
        Cat::Shell => "shell",
        Cat::Look => "directlook",
        Cat::Addons => "addons",
        Cat::Advanced => "advanced",
        Cat::About => "about",
    }
}

/// A sub-page's name in `--settings=` arguments (after its category's and a `/`).
pub fn arg_of(sub: Sub) -> &'static str {
    match sub {
        Sub::GeneralLanguage => "language",
        Sub::GeneralStartup => "startup",
        Sub::GeneralOps => "operations",
        Sub::GeneralBackup => "backup",
        Sub::AppearanceTheme => "theme",
        Sub::AppearanceWindow => "window",
        Sub::AppearanceBars => "bars",
        Sub::AppearanceSidebar => "sidebar",
        Sub::AppearanceHome => "home",
        Sub::Tabs => "tabs",
        Sub::TwinPane => "twinpane",
        Sub::FilesView => "view",
        Sub::FilesLayout => "layout",
        Sub::FilesBehaviour => "behaviour",
        Sub::FilesDelete => "delete",
        Sub::FilesCopy => "copy",
        Sub::FilesArchives => "archives",
        Sub::FilesSizes => "sizes",
        Sub::FilesPreview => "preview",
        Sub::Tags => "tags",
        Sub::Aliases => "aliases",
        Sub::FileTypes => "filetypes",
        Sub::ContextMenu => "contextmenu",
        Sub::Shortcuts => "shortcuts",
        Sub::Scrolling => "scrolling",
        Sub::HyperSearch => "hypersearch",
        Sub::FileSearch => "files",
        Sub::DockGeneral => "dock",
        Sub::DockLeft => "dockleft",
        Sub::DockMiddle => "dockmiddle",
        Sub::DockRight => "dockright",
        Sub::Desktop => "desktop",
        Sub::Integration => "integration",
        Sub::LookWindow => "window",
        Sub::LookContent => "content",
        Sub::LookTypes => "files",
        Sub::Addons => "addons",
        Sub::Ferry => "ferry",
        Sub::Organizer => "organizer",
        Sub::Performance => "performance",
        Sub::Admin => "admin",
        Sub::Developer => "developer",
        Sub::Diagnostics => "diagnostics",
        Sub::Speed => "speed",
        Sub::About => "about",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sub_page_is_in_exactly_one_category() {
        let mut seen = std::collections::HashSet::new();
        for i in &SUBS {
            assert!(seen.insert(i.sub), "{:?} is listed twice", i.sub);
            assert!(CATS.iter().any(|c| c.0 == i.cat), "{:?}'s category is not in the list", i.sub);
            assert_eq!(cat_of(i.sub), i.cat);
            assert_eq!(place_from_arg(&format!("{}/{}", arg_of_cat(i.cat), arg_of(i.sub))), Place::sub(i.sub), "{:?}", i.sub);
        }
        // every category has at least one sub-page that is ready (else it would be an empty entry in the list; the Dock and the
        // shell are Windows' own, and the list leaves an empty category out)
        for (cat, _, _) in CATS {
            assert!(!subs(cat).is_empty() || matches!(cat, Cat::Tabs | Cat::ContextMenu) || (cfg!(not(windows)) && cat == Cat::Shell), "{cat:?} has nothing ready");
        }
    }

    #[test]
    fn going_up_from_a_sub_page_lands_on_its_category() {
        // a category of several sub-pages: from one of them up to the list of cards, and no further
        assert_eq!(up(Place::sub(Sub::FilesLayout)), Some(Place::cat(Cat::Files)));
        assert_eq!(up(Place::cat(Cat::Files)), None);
        // a category of one sub-page has no list of cards: its sub-page is the top
        assert_eq!(up(Place::sub(Sub::About)), None);
    }

    #[test]
    fn old_settings_arguments_still_open_the_same_place() {
        // the names `--settings=` took before the categories, and the page each opened then
        for (arg, page) in [
            ("speed", Page::Speed),
            ("dock", Page::Dock),
            ("filetypes", Page::FileTypes),
            ("hypersearch", Page::Search),
            ("addons", Page::Addons),
            ("about", Page::About),
            ("look", Page::Look),
            ("", Page::Look),
        ] {
            assert_eq!(place_from_arg(arg), from_old(page), "--settings={arg}");
        }
        // the three that named a whole page of many parts open the category now
        assert_eq!(place_from_arg("general"), Place::cat(Cat::General));
        assert_eq!(place_from_arg("appearance"), Place::cat(Cat::Appearance));
        assert_eq!(place_from_arg("advanced"), Place::cat(Cat::Advanced));
        // a category's own name opens it (its list of cards)
        assert_eq!(place_from_arg("files"), Place::cat(Cat::Files));
        assert_eq!(place_from_arg("shell"), Place::cat(Cat::Shell));
        // DirectLook's own "Settings" (its tray menu) opens its page, as it always did (review)
        assert_eq!(place_from_arg("directlook"), Place::sub(Sub::LookWindow));
        // a sub-page of the old page's category holds what the old page had
        for page in [Page::General, Page::Appearance, Page::Advanced] {
            let old = from_old(page);
            assert!(subs(old.cat).iter().any(|i| Some(i.sub) == old.sub));
        }
    }
}
