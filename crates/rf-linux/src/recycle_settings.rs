//! rf-win's `recycle_settings`: the Recycle Bin's own settings (its size per drive, the delete confirmation), which Windows keeps.
//! The desktop's trash keeps none of them: the dialog shows no drives and asks for the confirmation, and nothing can be written.

use rf_core::recycle_bin::{BinSettings, BinSettingsStore, Changes};

pub struct SystemBinSettings;

impl BinSettingsStore for SystemBinSettings {
    fn read(&self) -> anyhow::Result<BinSettings> {
        Ok(BinSettings { volumes: Vec::new(), confirm_delete: true, confirm_locked: false })
    }

    fn write(&self, _changes: &Changes) -> anyhow::Result<()> {
        anyhow::bail!("the trash has no settings of its own on Linux")
    }
}
