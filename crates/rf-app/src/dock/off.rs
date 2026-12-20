//! The dock where there is none (Linux: docs/linux-plan.th.md, step 2). It stands over the Windows taskbar and is made of Windows'
//! own parts, so it is left out as a whole, and this file takes the place of `mod.rs`: only what the rest of the app asks of the dock
//! whether there is one or not. The settings of the dock stay in the settings file (the same file opens on both systems).

// (parts of these only the dock itself uses)
#[allow(dead_code)]
pub(crate) mod look;
#[allow(dead_code)]
pub(crate) mod parts;
#[allow(dead_code)]
pub mod size_pref;

pub mod control {
    /// The single-instance group of the dock's process (`control.rs`): nobody answers to it here.
    pub const APP: &str = "rusty-explorer-dock";
}

pub mod actions {
    /// The command line that opens a folder with `path` selected in it, as `actions.rs` has it.
    pub fn show_in_folder_args(path: &std::path::Path) -> Vec<String> {
        vec![format!("/select,{}", path.display())]
    }

    /// Starts Rusty Explorer again with these arguments: a second launch, which the running one answers.
    pub(crate) fn run_rustyfiles(args: Vec<String>) {
        std::thread::spawn(move || {
            if let Err(e) = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(&args).spawn()) {
                log::warn!("cannot start Rusty Explorer {args:?}: {e}");
            }
        });
    }
}
