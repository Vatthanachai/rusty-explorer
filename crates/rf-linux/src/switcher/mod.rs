//! rf-win's `switcher` is the Dock's window switcher, which lists and brings forward other programs' windows. Wayland does not let a
//! program see or raise other windows; only `activate`, which rf-app also uses for its own windows, is here.

pub mod activate;
