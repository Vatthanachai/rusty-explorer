//! rf-win's `signature`: a Windows program's Authenticode signatures, read and checked by Windows (WinVerifyTrust). Linux has no such
//! check: [`read`] says nothing, and Properties shows no signatures.

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub signer: String,
    pub issuer: String,
    pub digest: String,
    pub timestamp_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Signatures {
    pub list: Vec<Signature>,
    pub verdict: Result<(), String>,
}

pub fn read(_path: &Path) -> Option<Signatures> {
    None
}
