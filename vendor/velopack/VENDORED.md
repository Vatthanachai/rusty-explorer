# Velopack 1.2.161, vendored with three changes

This is the `velopack` crate 1.2.161 from crates.io (MIT, https://github.com/velopack/velopack), used through
`[patch.crates-io]` in the workspace's Cargo.toml.

The one change, in `src/download.rs` (`get_download_agent`): the HTTP agent verifies servers with ureq's platform verifier,
that is Windows' own certificate store and policy, instead of only the roots built into the program (webpki). Behind a proxy,
a filter or a company network that adds its own root certificate to Windows, the update check failed with "invalid peer
certificate: UnknownIssuer" (rustyfiles issue 121). `Cargo.toml` turns on ureq's `platform-verifier` feature for it.

To move to a newer Velopack: copy the new crate here and make the same changes again (or drop this folder and the patch line
if Velopack lets the TLS roots be chosen by then).

The second change, in `src/manager.rs` (`download_and_apply_delta_updates`): each delta package's download progress is
passed on into the overall progress (0-70 %) instead of `None`. A single delta showed 0 % until it had arrived, minutes on a slow
line (a Discord report: "stuck at 0% for ~10 minutes, then suddenly ready").

The third change, in `Cargo.toml` and `src/bundle.rs`: zip 9.3 (the version the workspace uses) instead of 8.6, whose
`ZipArchive::extract` and `ZipStreamReader` have known flaws (RUSTSEC-2026-0367 to -0369, -0429, -0545 to -0548). Velopack
calls neither, but zip 8.6 was in the program all the same. zip 9's `ZipFile::name()` returns a `Result`: an entry whose name
does not decode is skipped where an entry that does not read already was, and `get_file_names` returns the error. Checked by
reading the real 1.2.2 package (the one Setup.exe carries) through `locator::find_local_full_packages`.
