//! Rusty Explorer's addition (see VENDORED.md): the desktop's file dialog through the desktop portal, with a title, filters and a
//! name to save as, which GPUI's own prompts do not take.

use std::path::PathBuf;

use anyhow::Context as _;
use ashpd::desktop::file_chooser::{FileFilter, OpenFileRequest, SaveFileRequest};

/// Shows the dialog and waits until it is closed; `None` when it was cancelled. `save_as` is the name a new file gets (the desktop
/// asks before one is replaced), without it an existing file is chosen, or a folder. Each filter is a label and its patterns.
/// Never on the interface thread.
pub fn pick(title: &str, folder: bool, save_as: Option<&str>, filters: &[(String, Vec<String>)]) -> anyhow::Result<Option<PathBuf>> {
    let filters = filters.iter().map(|(label, globs)| globs.iter().fold(FileFilter::new(label), |f, g| f.glob(g)));
    let answer = smol::block_on(async {
        match save_as {
            Some(name) => SaveFileRequest::default().title(title).current_name(name).filters(filters).send().await,
            None => OpenFileRequest::default().title(title).directory(folder).filters(filters).send().await,
        }
        .and_then(|r| r.response())
    });
    let files = match answer {
        Ok(files) => files,
        // (closing the window is "cancelled" on one desktop and "ended in another way" on the next)
        Err(ashpd::Error::Response(_)) => return Ok(None),
        Err(e) => return Err(e).context("the desktop portal's file dialog"),
    };
    let uri = files.uris().first().context("the desktop portal named no file")?;
    let path = url::Url::parse(uri.as_str()).ok().and_then(|u| u.to_file_path().ok());
    path.map(Some).with_context(|| format!("not a file of this computer: {}", uri.as_str()))
}
