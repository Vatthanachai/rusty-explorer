//! rf-win's `dll_search` (item 5 of the hardening plan): Windows takes a DLL asked for by name from the current folder and PATH.
//! Linux's loader does neither (only `LD_LIBRARY_PATH`, the system's folders and the program's own RUNPATH): there is nothing to limit.

/// Nothing to do on Linux; `true` as the limit holds already.
pub fn limit() -> bool {
    true
}
