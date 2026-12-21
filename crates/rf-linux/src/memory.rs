//! rf-win's `memory` gives the pages a closed viewer used back to Windows. The C library keeps freed memory on Linux, and the kernel
//! takes back what is not used when it needs it.

pub fn trim_working_set() {}
