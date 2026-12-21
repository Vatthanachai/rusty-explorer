//! rf-win's `tasklist`: the windows on the taskbar. Wayland does not tell a program about other programs' windows.

/// The processes that show a window and run `exe`: not known, none.
pub fn processes_with_task_windows(_exe: &std::path::Path) -> Vec<u32> {
    Vec::new()
}
