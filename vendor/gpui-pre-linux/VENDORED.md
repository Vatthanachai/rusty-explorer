# gpui-pre-linux 0.3.11, vendored with thirteen changes

This is the `gpui-pre-linux` crate 0.3.11 from crates.io (Apache-2.0, a snapshot of Zed's `gpui_linux`,
https://github.com/zed-industries/zed), used through `[patch.crates-io]` in the workspace's Cargo.toml, without its
`Cargo.lock`, `Cargo.toml.orig` and cargo's own marker files.

The first change: the clipboard can be read and written by its formats (MIME types). GPUI's own clipboard carries text and pictures only,
and on Wayland no other connection of the program may reach the clipboard, so a file manager could neither copy nor paste files.

- `src/linux/raw_clipboard.rs` is new and public as `gpui_linux::raw_clipboard`: `sequence`, `formats`, `read` and `write`. It remembers
  what is on the clipboard, and hands a `write` to the interface thread through a channel in the event loop.
- `src/linux/wayland/clipboard.rs` and `client.rs`: tell it about every new selection, and offer and send what it wrote.
- `src/linux/x11/clipboard.rs` and `client.rs`: the same, with the XFixes extension telling about changes (`xfixes` feature of
  `x11rb` in `Cargo.toml`).
- `src/gpui_linux.rs` and `src/linux.rs`: the module is declared and exported.

The second change: dragging files. `src/linux/dnd_hint.rs` (what a drop would do, what the source allows, which keys decided) and
`src/linux/raw_drag.rs` (a drag begun at any moment of a press, its end told) are new and public; `src/linux/x11/drag.rs` is the source's
side of XDND, which the crate did not have. A drop is finished after it was handled, and told as a copy where the source allows one.
Files that come over a window last used with the keyboard are preceded by a move of the pointer, without which GPUI drops them nowhere.

The third change: `src/linux/open_with.rs` is new and public, the desktop portal's chooser of a program for a file. It is here because
the crate already talks to the portal (`ashpd`).

The fourth change: `src/linux/file_chooser.rs` is new and public, the portal's file dialog with a title, filters and a name to save as,
which GPUI's own prompts do not take. It may be called from any thread but the interface's.

The fifth change: popups on Wayland (`src/linux/wayland/client.rs`, `window.rs`). A press in another window of the program closes the
popups that hold a grab and goes no further, as in GTK: the compositor closes them only for a press in another program. And a popup
asks for a grab only on the topmost grabbing one, since anything else ends the connection. And a popup the pointer is not in says so,
instead of giving a place in another window. A size asked for before the first configure is applied after it, not dropped.

The sixth change: a window's place on X11 (`src/linux/x11/client.rs`, `window.rs`). The server tells it inside the window manager's
frame; it is asked for the place on the screen, which the program's menus are placed by.

The seventh change: a popup opened with `focus` gets the keyboard on X11 (`src/linux/x11/client.rs`). Window managers leave popups
alone, so the keys of the window with the focus are handed to the topmost one, and it is left on a press in an ordinary window.

The eighth change: `src/linux/shifted_keys.rs` is new and public: the sign each key of the number row gives with Shift on the layout in
use, which is how GPUI reports such a press. The Wayland and X11 clients read it again whenever the layout may have changed.

The ninth change: a window on Wayland opens no larger than the room the compositor says its screen has (`configure_bounds`, in
`src/linux/wayland/window.rs`). A program there cannot ask for the size of the screen its window will be on. And a
window no longer maximized takes the size the compositor gives it.

The tenth change: a shortcut on a layout without Latin letters is read by the sign a US keyboard has on the key (`us_sign` in
`src/linux/platform.rs`), for every key and not only for those that give no ASCII there.

The eleventh change: `src/linux/desktop_settings.rs` is new and public: the accent colour, the animations and the scrollbars the desktop
asks for, through its portal, now and after each change.

The twelfth change: `src/linux/activation.rs` is new and public: a token to come to the front that another program passed on (a second
launch, a clicked notification) is used by the next window on Wayland that is activated or opened (`client.rs`, `window.rs`). On X11 it tells
the desktop that a launch is over.

The thirteenth change: `src/linux/kde_shortcut.rs` is new and public: one shortcut for the whole desktop on KDE, held by its KGlobalAccel
service over D-Bus.

The commit that added this folder holds the crate as published, so `git log -p` on it shows exactly what is ours. The crate is not a
member of the workspace, so `cargo test --workspace` does not run its tests: to run them, copy the folder elsewhere and give its
`gpui` dependency the `test-support` feature.

To update: take the new version's files from crates.io over this folder, put the change back, and set the versions that follow GPUI.
