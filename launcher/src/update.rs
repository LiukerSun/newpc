//! The download path is fixed. Only release metadata comes from the feed.
use crate::{http, setup, Result, SERVER};
use sha2::{Digest, Sha256};

#[derive(Debug, serde::Deserialize)]
pub struct Release {
    pub tag: String,
    digest: String,
}

fn version(tag: &str) -> Option<[u64; 5]> {
    let (core, build) = tag.strip_prefix('v')?.split_once("-build.")?;
    fn numbers<const N: usize>(s: &str) -> Option<[u64; N]> {
        let mut parts = s.split('.');
        let mut out = [0; N];
        for part in &mut out {
            let digits = parts.next()?;
            if !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *part = digits.parse().ok()?;
        }
        parts.next().is_none().then_some(out)
    }
    let [major, minor, patch] = numbers(core)?;
    let [run, attempt] = numbers(build)?;
    Some([major, minor, patch, run, attempt])
}

pub fn current() -> String {
    match (
        option_env!("GITHUB_RUN_NUMBER"),
        option_env!("GITHUB_RUN_ATTEMPT"),
    ) {
        (Some(run), Some(attempt)) => {
            format!("v{}-build.{run}.{attempt}", env!("CARGO_PKG_VERSION"))
        }
        _ => format!("v{}", env!("CARGO_PKG_VERSION")),
    }
}

pub fn badge() -> String {
    let tag = current();
    match tag.split_once("-build.") {
        Some((core, build)) => format!("{core}  ·  #{build}"),
        None => format!("{tag}    /    x64"),
    }
}

fn newer(tag: &str, local: &str) -> Result<bool> {
    let remote = version(tag).ok_or("服务器返回的版本号无效")?;
    if let Some(local) = version(local) {
        return Ok(remote > local);
    }
    let local = version(&format!("{local}-build.0.0")).ok_or("本机版本号无效")?;
    Ok(remote[..3] > local[..3])
}

fn parse(bytes: &[u8], local: &str) -> Result<Option<Release>> {
    let release: Release = serde_json::from_slice(bytes).map_err(|_| "无法读取更新信息")?;
    if !release
        .digest
        .strip_prefix("sha256:")
        .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("更新清单缺少有效的 SHA256 校验值".into());
    }
    Ok(newer(&release.tag, local)?.then_some(release))
}

fn fetch(base: &str, name: &str, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    http::get(base, name, limit, |chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(bytes)
}

pub fn check() -> Result<Option<Release>> {
    latest(SERVER)
}

pub(crate) fn latest(base: &str) -> Result<Option<Release>> {
    parse(&fetch(base, "release.json", 4096)?, &current())
}

fn verified(bytes: &[u8], release: &Release) -> Result<()> {
    let digest = format!("sha256:{:x}", Sha256::digest(bytes));
    if !digest.eq_ignore_ascii_case(&release.digest) {
        return Err("新版文件的 SHA256 不匹配，已保留当前版本。请稍后重新检查更新。".into());
    }
    let pe = bytes
        .get(0x3c..0x40)
        .map(|n| u32::from_le_bytes(n.try_into().unwrap()) as usize);
    if !bytes.starts_with(b"MZ")
        || !pe.is_some_and(|at| bytes.get(at..at + 6) == Some(b"PE\0\0\x64\x86"))
    {
        return Err("下载的文件不是有效的 Windows x64 程序。".into());
    }
    Ok(())
}

pub fn install(release: Release) -> Result<()> {
    setup::update(&download(SERVER, release)?)
}

pub(crate) fn download(base: &str, release: Release) -> Result<Vec<u8>> {
    if !newer(&release.tag, &current())? {
        return Err("目标版本已经过期，请重新检查更新。".into());
    }
    let bytes = fetch(base, "NewPC.exe", 16 * 1024 * 1024)?;
    verified(&bytes, &release)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_order() {
        assert!(newer("v3.11.0-build.1.1", "v3.10.1-build.99.1").unwrap());
        assert!(newer("v3.11.0-build.10.2", "v3.11.0-build.10.1").unwrap());
        assert!(!newer("v3.11.0-build.10.2", "v3.11.0").unwrap());
        assert!(!newer("v3.11.0-build.10.2", "v3.11.0-build.10.2").unwrap());
        assert!(!newer("v3.10.1-build.12.1", "v3.11.0").unwrap());
        for bad in ["v3.5.0-beta", "v3.5.0-build.1.1.1", "v3.+5.0-build.1.2"] {
            assert!(version(bad).is_none());
        }
    }
    #[test]
    fn rejects_broken_feed_or_bad_executable() {
        assert!(parse(
            br#"{"tag":"v3.12.0-build.1.1","digest":"sha256:bad"}"#,
            "v3.11.0"
        )
        .is_err());
        let bytes = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let digest = format!("sha256:{:x}", Sha256::digest(&bytes));
        let data = serde_json::json!({"tag":"v3.12.0-build.1.1","digest":digest}).to_string();
        let mut info = parse(data.as_bytes(), "v3.11.0").unwrap().unwrap();
        verified(&bytes, &info).unwrap();
        assert!(verified(&bytes[1..], &info).is_err());
        info.digest = format!("sha256:{:x}", Sha256::digest(b"MZ"));
        assert!(verified(b"MZ", &info).is_err());
    }
}
