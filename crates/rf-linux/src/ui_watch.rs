//! rf-win's `ui_watch` asks the UI thread through a Windows message every two seconds and logs a hold (issue 748). Linux has no such
//! message to send it; the detailed stall trace of rf-app still works there.

pub fn start(_what: &'static str) {}
