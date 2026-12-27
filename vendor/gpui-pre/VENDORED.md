# gpui-pre 0.3.11, vendored with three changes

This is the `gpui-pre` crate 0.3.11 from crates.io (Apache-2.0, a snapshot of Zed's `gpui`,
https://github.com/zed-industries/zed), used through `[patch.crates-io]` in the workspace's Cargo.toml, without its `Cargo.lock`,
`Cargo.toml.orig`, cargo's own marker files, and its examples, benches, tests and docs (with their entries in `Cargo.toml`).

The first change: lines of Thai, Lao, Khmer and Burmese break between words (`break_indices` in `src/text_system/line_wrapper.rs`). These
languages put no spaces between words, and GPUI looked for line breaks without the dictionaries that know them. A phrase was
one long word: it left most of a line empty and moved to the next one, or was cut in the middle of a word. The dictionaries are
those of `icu_segmenter`, already in the build; they add about 1 MB to the program.

The second change: a line with right-to-left letters (Hebrew, Arabic, Persian) wraps in reading order (`layout_rtl_rows` and
`rows_in_reading_order` in `src/text_system/line_layout.rs`). GPUI looked for the places to cut by walking the glyphs as they are
drawn. DirectWrite gives those of a right-to-left run from the right, so the line was cut after its first letter and the rest was
painted outside the box; on Linux the rows stood from the last to the first. Now each row is cut in reading order and shaped on
its own, in the paragraph's direction. Colours and underlines (`paint_line`, `paint_line_background` in `line.rs`) follow glyphs
whose place in the text goes back. A line whose first letter is right-to-left (or a right-to-left mark) is laid out in that direction as well when it
fits (`shape`), if the app asks for it (`set_directed_lines`, for an interface in such a language): its full stop stood at the
wrong end. `with_lines_as_typed` leaves an edit box out of that. Any other text goes the old way.

The third change: a window can be laid out from the right (`Window::set_right_to_left`), for an interface in Hebrew, Arabic or
Persian. Its boxes are given to the layout engine with the right-to-left direction it knows already (`src/taffy.rs`), and what a style
says of the left it then says of the right (`Style::mirror` in `src/style.rs`, called where `div.rs` and `canvas.rs` work a style out).
Bounds, the pointer and scroll offsets stay counted from the left; a box that scrolls sideways starts at its right end
(`clamp_scroll_position` in `src/elements/div.rs`). `with_right_to_left` leaves a part of the window out of it. A window that does
not ask is laid out as before.

The commit that added this folder holds the crate as published, so `git log -p` on it shows exactly what is ours. The crate is not a
member of the workspace, so `cargo test --workspace` does not run its tests; `line_breaks` in `crates/rf-app` tests the changes.

To update: take the new version's files from crates.io over this folder, put the changes back, and set the versions that follow GPUI.
