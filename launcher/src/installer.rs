use crate::{err, Result};
use std::{fs::File, io::Read, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Installer {
    Inno,
    Nsis,
    Chrome,
    SevenZip,
}

impl Installer {
    pub(crate) fn args(self) -> &'static [&'static str] {
        match self {
            Self::Inno => &[
                "/SP-",
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/NOCLOSEAPPLICATIONS",
                "/NORESTARTAPPLICATIONS",
            ],
            Self::Nsis | Self::SevenZip => &["/S"],
            Self::Chrome => &["/silent", "/install"],
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Inno => "Inno Setup",
            Self::Nsis => "NSIS",
            Self::Chrome => "Chrome",
            Self::SevenZip => "7-Zip",
        }
    }
}

// Inspect only the installer stub. Never run an EXE to probe its switches.
fn identify(bytes: &[u8]) -> Option<Installer> {
    if !bytes.starts_with(b"MZ") {
        return None;
    }
    let offset = u32::from_le_bytes(bytes.get(60..64)?.try_into().ok()?) as usize;
    if bytes.get(offset..offset + 4)? != b"PE\0\0" {
        return None;
    }
    let contains = |pattern: &[u8]| bytes.windows(pattern.len()).any(|w| w == pattern);
    let inno = contains(b"Inno Setup Setup Data (") && contains(b"rDlPtS");
    let nsis = contains(b"\xef\xbe\xad\xdeNullsoftInst");
    match (inno, nsis) {
        (true, false) => Some(Installer::Inno),
        (false, true) => Some(Installer::Nsis),
        _ => None,
    }
}

pub(crate) fn detect(path: &Path, id: &str) -> Result<Installer> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(err)?
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if let Some(kind) = identify(&bytes) {
        return Ok(kind);
    }
    match id.to_ascii_lowercase().as_str() {
        "google.chrome" => Ok(Installer::Chrome),
        "7zip.7zip" => Ok(Installer::SevenZip),
        _ => Err("跳过：无法识别静默安装参数，请改用 MSI 或 WinGet".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_stubs_and_rejects_ambiguous_input() {
        let mut bytes = vec![0; 64];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60] = 64;
        bytes.extend_from_slice(b"PE\0\0");
        assert_eq!(identify(&bytes), None);
        let mut inno = bytes.clone();
        inno.extend_from_slice(b"Inno Setup Setup Data (6.7.0)\0rDlPtS");
        assert_eq!(identify(&inno), Some(Installer::Inno));
        let nsis = b"\xef\xbe\xad\xdeNullsoftInst";
        bytes.extend_from_slice(nsis);
        assert_eq!(identify(&bytes), Some(Installer::Nsis));
        inno.extend_from_slice(nsis);
        assert_eq!(identify(&inno), None);
        assert_eq!(identify(b"NullsoftInst"), None);
    }
    #[test]
    fn inspect_samples() {
        if let Some(dir) = std::env::var_os("NEWPC_SAMPLE_DIR") {
            for name in [
                "AuthorSoftware.NVMWindows",
                "Warp.Warp",
                "Git.Git",
                "Microsoft.VisualStudioCode",
            ] {
                assert_eq!(
                    detect(&Path::new(&dir).join(name), "Sample.Unknown").unwrap(),
                    Installer::Inno
                );
            }
            assert_eq!(
                detect(
                    &Path::new(&dir).join("ClashVergeRev.ClashVergeRev"),
                    "Sample.Unknown"
                )
                .unwrap(),
                Installer::Nsis
            );
        }
    }
}
