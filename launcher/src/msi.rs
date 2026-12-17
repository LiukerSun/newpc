use crate::wide;
use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::*;

#[derive(Default)]
struct Handle(MSIHANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                MsiCloseHandle(self.0);
            }
        }
    }
}

// Read public directory identifiers without invoking the installer or custom actions.
pub fn directory_property(path: &Path) -> Option<&'static str> {
    let filename: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut db = Handle::default();
    let mut view = Handle::default();
    let query = wide("SELECT \x60Directory\x60 FROM \x60Directory\x60");
    let mut properties = Vec::new();
    unsafe {
        if MsiOpenDatabaseW(filename.as_ptr(), null(), &mut db.0) != 0
            || MsiDatabaseOpenViewW(db.0, query.as_ptr(), &mut view.0) != 0
            || MsiViewExecute(view.0, 0) != 0
        {
            return None;
        }
        loop {
            let mut row = Handle::default();
            if MsiViewFetch(view.0, &mut row.0) != 0 {
                break;
            }
            let mut buf = [0u16; 80];
            let mut len = buf.len() as u32;
            if MsiRecordGetStringW(row.0, 1, buf.as_mut_ptr(), &mut len) == 0 {
                properties.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
        }
    }
    [
        "INSTALLDIR",
        "INSTALLFOLDER",
        "APPLICATIONFOLDER",
        "APPDIR",
        "INSTALLLOCATION",
    ]
    .into_iter()
    .find(|key| properties.iter().any(|s| s == key))
}

#[cfg(test)]
#[test]
fn check_cc_switch() {
    if let Some(sample) = std::env::var_os("NEWPC_MSI_SAMPLE") {
        assert_eq!(directory_property(Path::new(&sample)), Some("INSTALLDIR"));
    }
}
