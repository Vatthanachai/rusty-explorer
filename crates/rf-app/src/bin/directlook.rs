#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! DirectLook: Quick Look, a process apart from rustyfiles.

fn main() {
    // DLLs asked for by name come from the program's folder and System32, not the current folder or PATH (hardening plan, item 5)
    rf_win::dll_search::limit();
    rf_app::look::app::main();
}
