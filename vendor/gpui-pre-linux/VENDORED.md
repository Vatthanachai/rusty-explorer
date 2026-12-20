# gpui-pre-linux 0.3.11, vendored with one change

This is the `gpui-pre-linux` crate 0.3.11 from crates.io (Apache-2.0, a snapshot of Zed's `gpui_linux`,
https://github.com/zed-industries/zed), used through `[patch.crates-io]` in the workspace's Cargo.toml, without its
`Cargo.lock`, `Cargo.toml.orig` and cargo's own marker files.

The change: the clipboard can be read and written by its formats (MIME types). GPUI's own clipboard carries text and pictures only,
and on Wayland no other connection of the program may reach the clipboard, so a file manager could neither copy nor paste files.

- `src/linux/raw_clipboard.rs` is new and public as `gpui_linux::raw_clipboard`: `sequence`, `formats`, `read` and `write`. It remembers
  what is on the clipboard, and hands a `write` to the interface thread through a channel in the event loop.
- `src/linux/wayland/clipboard.rs` and `client.rs`: tell it about every new selection, and offer and send what it wrote.
- `src/linux/x11/clipboard.rs` and `client.rs`: the same, with the XFixes extension telling about changes (`xfixes` feature of
  `x11rb` in `Cargo.toml`).
- `src/gpui_linux.rs` and `src/linux.rs`: the module is declared and exported.

The commit that added this folder holds the crate as published, so `git log -p` on it shows exactly what is ours. The crate is not a
member of the workspace, so `cargo test --workspace` does not run its tests: to run them, copy the folder elsewhere and give its
`gpui` dependency the `test-support` feature.

To update: take the new version's files from crates.io over this folder, put the change back, and set the versions that follow GPUI.
