//! The video thumbnail helper on Linux: there is none. It decodes on the graphics card through rustdecoder's D3D11 route, which only
//! Windows has, so `--thumb-helper` ends at once; `video_thumb` takes that as a failure, stops asking after `GIVE_UP_AFTER` of them,
//! and the system's thumbnail is used (docs/linux-plan.th.md).

pub const ARG: &str = "--thumb-helper";

pub fn is_arg(first: Option<&str>) -> bool {
    first == Some(ARG)
}

/// No helper: the exit code of a request that can't be served.
pub fn run() -> i32 {
    1
}
