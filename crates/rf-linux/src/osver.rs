//! rf-win's `osver`: the Windows build. There is none on Linux; [`build`] is above every build rf-app compares with, so what it does
//! only for older Windows (Windows 10's border on top of the window) is not done.

pub fn build() -> u32 {
    u32::MAX
}
