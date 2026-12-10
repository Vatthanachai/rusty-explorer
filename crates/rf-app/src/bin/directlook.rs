#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! DirectLook: Quick Look, a process apart from rustyfiles.

fn main() {
    rf_app::look::app::main();
}
