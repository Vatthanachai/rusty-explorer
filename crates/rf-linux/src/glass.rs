//! HyperGlass where there is none. rf-win's engine is Direct3D and the Windows compositor from end to end; here every window is
//! told that it has no glass, and rf-app then paints the plain fill it has for a window whose glass failed. Only the names rf-app
//! asks for are here, as in rf-win's `glass`.

/// What a window's glass is doing. (Never `Starting` or `Running` here.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlassState {
    Off,
    Starting,
    Running,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub opacity: f32,
    pub dy: f32,
    pub blur: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassOptions {
    pub dark: bool,
    pub radius_px: Option<f32>,
    pub cut_corners: bool,
    pub shape: Option<[f32; 4]>,
    pub shadow: Option<Shadow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    Off,
    Session,
    Affinity,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookParams {
    pub frost: f32,
    pub tint: f32,
    pub refraction: f32,
    pub saturation: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LensSpec {
    pub key: u64,
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    pub radius: f32,
}

/// Whether the window got glass: never.
pub fn attach(_hwnd: isize, _dark: bool) -> bool {
    false
}

pub fn attach_with(_hwnd: isize, _opts: GlassOptions) -> bool {
    false
}

pub fn detach(_hwnd: isize) {}

pub fn state(_hwnd: isize) -> GlassState {
    GlassState::Off
}

pub fn capture_mode() -> CaptureMode {
    CaptureMode::Off
}

pub fn set_dark(_hwnd: isize, _dark: bool) {}

pub fn set_lens(_hwnd: isize, _slot: u8, _lens: Option<LensSpec>, _animate: bool) {}

pub fn set_look(_params: LookParams) {}

pub fn set_rim_cap(_hwnd: isize, _cap: Option<f32>) {}

pub fn set_freeze_when_behind(_on: bool) {}

pub fn set_freezable(_hwnd: isize, _on: bool) {}

pub fn pointer_over(_hwnd: isize) {}

pub fn exclude_from_capture(_hwnd: isize, _on: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// rf-app falls back to its plain fill on exactly these two answers.
    #[test]
    fn no_window_ever_gets_glass() {
        assert!(!attach(1, true));
        assert_eq!(state(1), GlassState::Off);
    }
}
