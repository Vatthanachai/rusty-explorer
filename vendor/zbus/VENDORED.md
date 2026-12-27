# zbus 5.19.0, vendored with one fix

RUSTSEC-2026-0724: a message whose header has a field with an unknown code, or an unknown flag, made zbus stop reading from the
connection. The app was then cut off from D-Bus until it was started again: no notifications, no portal's file dialogs, no keyring.
zbus fixed it in 6.9.0 only, and the crates GPUI's Linux layer and accessibility use (`accesskit_unix`, `atspi`, `ashpd`, `oo7`)
need zbus 5.

What was changed, as in https://github.com/z-galaxy/zbus/pull/2251 and zbus 6.0's flags:

- `src/message/field_code.rs`, `src/message/fields.rs`: a field with an unknown code is skipped; the code 0 is still an error;
- `src/message/header.rs`: an unknown flag is left out.

`Cargo.toml` is the published one without the examples, benchmarks and tests, which are not here. The test is
`rf-linux`'s `toast_post::tests::an_unknown_header_field_or_flag_is_ignored`.

**`cargo deny` no longer reports advisories of zbus**, because this copy does not come from crates.io: look at
https://rustsec.org/packages/zbus.html at each release. Remove this folder and its line in the root `Cargo.toml` once every crate
above takes zbus 6.9 or later.
