//! What macOS and Linux share.

use super::OsInfo;

pub(crate) fn uname() -> OsInfo {
    let text = |field: &[std::ffi::c_char]| {
        let bytes: Vec<u8> = field
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| u8::from_ne_bytes(c.to_ne_bytes()))
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    // SAFETY: `utsname` is plain character arrays, for which all zeroes is
    // a valid value, and `uname` only writes into it.
    let info = unsafe {
        let mut info: libc::utsname = std::mem::zeroed();
        libc::uname(&mut info);
        info
    };
    OsInfo {
        name: text(&info.sysname),
        release: text(&info.release),
        machine: text(&info.machine),
    }
}
