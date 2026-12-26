# gpui-pre 0.3.11, vendored with one change

This is the `gpui-pre` crate 0.3.11 from crates.io (Apache-2.0, a snapshot of Zed's `gpui`,
https://github.com/zed-industries/zed), used through `[patch.crates-io]` in the workspace's Cargo.toml, without its `Cargo.lock`,
`Cargo.toml.orig`, cargo's own marker files, and its examples, benches, tests and docs (with their entries in `Cargo.toml`).

The change: lines of Thai, Lao, Khmer and Burmese break between words (`break_indices` in `src/text_system/line_wrapper.rs`). These
languages put no spaces between words, and GPUI looked for line breaks without the dictionaries that know them. A phrase was
one long word: it left most of a line empty and moved to the next one, or was cut in the middle of a word. The dictionaries are
those of `icu_segmenter`, already in the build; they add about 1 MB to the program.

The commit that added this folder holds the crate as published, so `git log -p` on it shows exactly what is ours. The crate is not a
member of the workspace, so `cargo test --workspace` does not run its tests; `line_breaks` in `crates/rf-app` tests the change.

To update: take the new version's files from crates.io over this folder, put the change back, and set the versions that follow GPUI.
