//! rf-win's `cert`: a certificate file's subject, issuer and dates, read by Windows' CryptoAPI. Not read on Linux (no X.509 reader in
//! the app yet): DirectLook's info pane shows the file as any other.

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct CertInfo {
    pub subject: String,
    pub issuer: String,
    pub not_before: i64,
    pub not_after: i64,
}

pub fn info(_path: &Path) -> Option<CertInfo> {
    None
}
