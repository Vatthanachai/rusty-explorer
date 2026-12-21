//! rf-win's `picker_uia` shows the Open / Save window's name box and buttons to screen readers through UI Automation. Linux's
//! counterpart is AT-SPI, not served yet: [`attach`] gives no handle, and the picker works without one, as on Windows when UI
//! Automation refuses.

/// Commands from a screen reader to the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerUiaCmd {
    SetName(String),
    Accept,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct PickerUiaConfig {
    pub title: String,
    pub edit_label: String,
    pub ok_label: String,
    pub cancel_label: String,
    pub initial_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerPart {
    Name,
    Accept,
    Cancel,
}

/// Never made on Linux ([`attach`] is None).
pub struct PickerUiaHandle {
    _none: (),
}

impl PickerUiaHandle {
    pub fn set_name(&self, _name: &str) {}

    pub fn set_bounds(&self, _part: PickerPart, _rect: (i32, i32, i32, i32)) {}
}

pub fn attach(_hwnd: isize, _cfg: PickerUiaConfig, _on_cmd: impl Fn(PickerUiaCmd) + Send + Sync + 'static) -> Option<PickerUiaHandle> {
    None
}
