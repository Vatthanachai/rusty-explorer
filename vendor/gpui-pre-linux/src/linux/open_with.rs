//! Rusty Explorer's addition (see VENDORED.md): the desktop's chooser of a program for a file, through the desktop portal.

use std::fs::{File, OpenOptions};
use std::path::Path;

use anyhow::Context as _;
use ashpd::desktop::{ResponseError, open_uri::OpenFileRequest};

/// Shows the chooser for `path` and waits until it is closed; the file opens with the program picked. Closing it without a choice is
/// no error. Never on the interface thread.
pub fn ask(path: &Path) -> anyhow::Result<()> {
    // (a program in a sandbox gets the file as it is opened here: to write only where the user can)
    let (file, writes) = match OpenOptions::new().read(true).write(true).open(path) {
        Ok(f) => (f, true),
        Err(_) => (File::open(path).with_context(|| path.display().to_string())?, false),
    };
    let answer = smol::block_on(async {
        OpenFileRequest::default()
            .ask(true)
            .writeable(writes)
            .send_file(&file)
            .await
            .and_then(|r| r.response())
    });
    match answer {
        Ok(()) | Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(()),
        Err(e) => Err(e).context("the desktop portal's Open with"),
    }
}
