# Contributing to Rusty Explorer

Thanks for wanting to help! Rusty Explorer has had pull requests from more than thirty people in its
first month; here is what makes yours easy to take.

## Where to start

- **Bugs, requests, ideas and questions:** [open an issue](https://github.com/Vatthanachai/rusty-explorer/issues/new/choose).
- **Security problems:** never in public: see [SECURITY.md](SECURITY.md).
- **Something to work on:** any open issue is fair game. If it is big, say in the issue that you
  are on it, so two people don't build the same thing.

## Building

You need [Rust](https://rustup.rs) (stable) and, on Windows, the Visual Studio Build Tools with the
"Desktop development with C++" workload.

```
cargo run --release -p rf-app --bin rusty-explorer   # run it
cargo test -p rf-app -p rf-win -p rf-core        # the main test suites
```

Try your change in a copy that does not touch your own settings:

```
$env:RUSTY_EXPLORER_CONFIG_DIR = "$env:TEMP\rf-test"; $env:RUSTY_EXPLORER_MULTI_INSTANCE = "1"
cargo run -p rf-app --bin rusty-explorer -- C:\some\folder
```

The macOS app (`macos/`, `crates/rf-mac`) is built on a Mac only; it is not part of the Windows
workspace. CI builds and starts it on macOS, so a pull request shows whether it still builds. Linux support is in progress
([docs/linux-plan.th.md](docs/linux-plan.th.md)): `rf-app` does not build on Linux yet, and CI tests the shared crates there.

## Pull requests

Working with an AI coding tool? Point it at [AGENTS.md](AGENTS.md) first: the same rules, written for it.

- **One change per pull request.** Small and focused PRs are reviewed and merged fastest; a PR that
  does three things usually waits for the slowest of them.
- **Say what was wrong and how you tried the fix**, with a picture for anything visible.
- **New settings are off by default** unless the change fixes something, and each has a switch of its
  own in Settings.
- **Commit titles:** short and plain English, under 72 characters.
- **Code comments** explain *why*, in plain English, the way the code around them does. The project
  does not run `rustfmt` on the whole tree: please don't reformat files you didn't change.
- **Tests:** add one for logic that can break (parsing, sorting, file operations). The suites must
  pass.

### Changes that read data from outside

Files the user opens or only selects (previews and thumbnails read them without asking), what comes
over the network or a pipe, the settings file and the registry are all written by someone else, and
some of them on purpose. A pull request that reads any of these:

- **Has a test with broken input:** cut short, a wrong length or count, a byte changed, empty. For a
  parser, a loop that changes a sample at random with a fixed seed and checks that nothing panics, the
  way `fuzz_never_panics` in `crates/rf-win/src/tray_wire/mod.rs` does.
- **Never `unwrap`s or `expect`s on that data**, and does not index or slice it unchecked: a bad
  value is an error the code returns, not a panic.
- **Bounds what it reads by size and count** before it allocates: a length field in the file is a
  claim, not a fact.
- **Does it off the interface thread**, so a slow or huge input does not hold the window still.

## Texts in the interface

The interface was first written in Turkish and is shown in 49 languages. A new text goes through
`t!("...")` with its English wording, plus a `("Turkish", "English")` row in
`crates/rf-app/src/i18n_en.rs`, whose Turkish text the translations are filed under; if you don't
know Turkish, write the English in both places and say so in the PR: the maintainer words the
Turkish and runs the translations for the other languages (`scripts/i18n_*.py`).

**Is a translation wrong in your language?** Most were made by a machine and no native speaker has read them. Open a "Wrong or odd
translation" issue for a text or two. To go through a whole language, ask for its table there, or make it yourself with
`python scripts/i18n_review.py de-DE --since v1.2.5`: a CSV file with the English beside the translation. Fill the column `correct`
where something is wrong and attach the file to the issue.

## License

Rusty Explorer is MIT licensed. By sending a pull request you agree that your contribution is released
under the same license.
