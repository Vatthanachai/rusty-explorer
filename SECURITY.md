# Security policy

## Supported versions

Only the latest release gets security fixes. Rusty Explorer updates itself (Settings › About), so the
latest version is one click or one restart away; WinGet and Scoop follow within a day.

| Version | Supported |
|---|---|
| Latest release | Yes |
| Anything older | No: update first |

## Checking a download

Each release's installers, portable zips, (from 1.2.5) the Mac disk image and zip and (from 1.3.0-beta.1) the Linux AppImage, .deb and .tar.gz can be checked two ways, both with tools of your own:

- **Built by this repository's release workflow:** GitHub keeps a signed build provenance attestation
  of each file, naming the workflow and the commit it was built from. With the
  [GitHub CLI](https://cli.github.com):

  ```
  gh attestation verify rusty-explorer-v1.2.5-win-x64-Setup.exe --repo Vatthanachai/rusty-explorer \
    --signer-workflow Vatthanachai/rusty-explorer/.github/workflows/fork-release.yml
  ```

  Keep `--signer-workflow`: without it, a file built by any workflow of the repository would pass, not
  only by the release workflow. A changed file has no attestation and fails.
- **Signed with the project's key:** the `.sha256` beside each file is signed with Ed25519 (`.sha256.sig`;
  the public key is `crates/rf-app/assets/release-key.der`), which is what the app's own update check
  verifies:

  ```
  openssl pkeyutl -verify -pubin -keyform DER -inkey release-key.der -rawin -in <file>.sha256 -sigfile <file>.sha256.sig
  ```

  and then that the file's SHA-256 is the one in the `.sha256`.

Releases made before the attestation was added (1.2.3 and older) have only the signature.

## Reporting a vulnerability

Please report security problems **privately**, not in a public issue:

- **GitHub:** [Report a vulnerability](https://github.com/Vatthanachai/rusty-explorer/security/advisories/new)
  (the repository's private security advisories). This is the preferred way.

Tell us what an attacker can do, on which version, and how to reproduce it (a proof of concept
helps). A file manager touches many things that come from elsewhere: archives, folders from other
users or the network, Git repositories, settings imports, other apps' Open / Save dialogs, Ferry
connections on the local network. Reports about any of them are welcome.

## What happens next

- We confirm the report, usually within a day.
- We fix it on `main` and ship it in the next release, which for a real vulnerability is soon:
  past reports were fixed within one to two days.
- The advisory is published once the fixed release is out, crediting you unless you prefer
  otherwise.

## Scope

In scope: the Rusty Explorer app for Windows, macOS and Linux, its Open / Save dialog component, the Dock and
desktop, DirectLook, Ferry, the archive and copy engines, the updater, and the HyperDownload
add-on. Out of scope: problems that need an attacker who already runs code as your user or as an
administrator, and bugs in Windows, macOS or a Linux desktop themselves (report those to their makers).

Thanks to everyone who has reported problems privately so far, among them Ruchir317.
