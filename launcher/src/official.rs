//! Vendor installers for the built-in x64 development tools only.
use crate::{download, err, http, install::msi, App, Result};
use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};

pub fn source(p: &App) -> Option<&'static str> {
    let tool = p.tool?;
    if p.target.is_some() {
        if let Some(m) = &p.manager {
            return Some(m.name());
        }
    }
    match tool.key {
        "go" => Some("Go 官网"),
        "rust" => Some("Rust 官网"),
        _ => None,
    }
}

pub(crate) fn metadata(host: &str, path: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    http::get(host, path, 12 * 1024 * 1024, |bytes| {
        data.extend_from_slice(bytes);
        Ok(())
    })?;
    Ok(data)
}

// Build the filename from a stable version; the feed cannot choose a host or a path.
fn go_releases(bytes: &[u8]) -> Result<Vec<(String, String)>> {
    let mut releases = Vec::new();
    let versions: Vec<serde_json::Value> =
        serde_json::from_slice(bytes).map_err(|_| "Go 版本信息格式错误")?;
    for v in versions {
        let Some(version) = v["version"].as_str() else {
            continue;
        };
        if v["stable"] != true
            || !version.starts_with("go1.")
            || !version[2..]
                .split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        {
            continue;
        }
        let name = format!("{version}.windows-amd64.msi");
        if let Some(file) = v["files"].as_array().and_then(|files| {
            files.iter().find(|f| {
                f["filename"] == name
                    && f["os"] == "windows"
                    && f["arch"] == "amd64"
                    && f["kind"] == "installer"
            })
        }) {
            if let Some(hash) = file["sha256"]
                .as_str()
                .filter(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                releases.push((version[2..].to_string(), hash.into()));
            }
        }
    }
    Ok(releases)
}

fn go_feed(all: bool) -> Result<Vec<u8>> {
    let path = if all {
        "dl/?mode=json&include=all"
    } else {
        "dl/?mode=json"
    };
    metadata("https://go.dev", path)
        .or_else(|_| metadata("https://golang.google.cn", path))
        .map_err(|e| format!("无法读取 Go 版本清单，请检查网络后重试。{e}"))
}

pub fn go_versions() -> Result<Vec<String>> {
    Ok(go_releases(&go_feed(true)?)?
        .into_iter()
        .map(|(v, _)| v)
        .collect())
}

fn go_msi(bytes: &[u8], target: Option<&str>) -> Result<(String, String)> {
    go_releases(bytes)?
        .into_iter()
        .find(|(v, _)| target.is_none_or(|t| v == t))
        .map(|(v, h)| (format!("go{v}.windows-amd64.msi"), h))
        .ok_or_else(|| {
            format!(
                "官网没有可用的 Go {} Windows x64 稳定版安装包",
                target.unwrap_or("")
            )
        })
}

struct Package(PathBuf);
impl Drop for Package {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        if let Some(dir) = self.0.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

fn fetch(key: &str, target: Option<&str>, report: &mut impl FnMut(String)) -> Result<Package> {
    let path = match key {
        "go" => {
            let (name, hash) = go_msi(&go_feed(target.is_some())?, target)?;
            download::verified("https://dl.google.com/go", &name, &name, &hash, report)
                .map_err(|e| format!("Go 官方安装包下载或校验失败（dl.google.com）。{e}"))?
        }
        "rust" => {
            const HOST: &str = "https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu";
            let data = metadata(HOST, "rustup-init.exe.sha256")
                .map_err(|e| format!("无法读取 Rust 官方校验值。{e}"))?;
            let hash = std::str::from_utf8(&data)
                .map_err(|_| "Rust 校验值格式错误")?
                .trim();
            download::verified(HOST, "rustup-init.exe", "rustup-init.exe", hash, report).map_err(
                |e| format!("Rust 官方安装包下载或校验失败（static.rust-lang.org）。{e}"),
            )?
        }
        _ => return Err("没有对应的官方安装程序".into()),
    };
    Ok(Package(path))
}

pub fn install(p: &App, report: &mut impl FnMut(String)) -> Result<String> {
    let key = p.tool.ok_or("仅支持内置环境")?.key;
    if let Some(v) = p.target.as_deref() {
        if let Some(manager) = &p.manager {
            let mut cmd = manager.install(v)?;
            report(format!("正在通过 {} 安装 {} {v}…", manager.name(), p.name));
            let result = cmd.creation_flags(0x08000000).output().map_err(err)?;
            return if result.status.success() {
                Ok(format!("已运行 {} {v} 安装命令", p.name))
            } else {
                Err(format!(
                    "{} {v} 安装失败 ({}) {}",
                    p.name,
                    result.status,
                    String::from_utf8_lossy(&result.stderr)
                        .trim()
                        .chars()
                        .take(400)
                        .collect::<String>()
                ))
            };
        }
    }
    report(format!("正在读取 {} 官方发布信息…", p.name));
    let pkg = fetch(key, p.target.as_deref(), report)?;
    let mut cmd = match key {
        "go" => msi(&pkg.0)?,
        "rust" => {
            let mut c = Command::new(&pkg.0);
            c.args([
                "-y",
                "--default-host",
                "x86_64-pc-windows-gnu",
                "--default-toolchain",
                p.target.as_deref().unwrap_or("stable"),
                "--profile",
                "default",
            ]);
            c
        }
        _ => return Err("不支持的环境".into()),
    };
    report(format!("已通过 SHA256 校验，正在安装 {}…", p.name));
    let status = cmd.creation_flags(0x08000000).status().map_err(err)?;
    match status.code() {
        Some(0) => Ok(format!("已校验并运行 {} 官方安装包", p.name)),
        Some(3010) => Ok("安装完成，重启后生效".into()),
        Some(1638 | 1603) if key == "go" && p.target.is_some() && !p.versions.is_empty() => {
            Err(format!("Windows 未能安装指定版本的 Go。当前版本为 {}，安装器可能拒绝降级。请核对所选版本及安装权限。",p.versions.join("、")))
        }
        Some(1603 | 1925 | 740) if key == "go" => {
            Err("Windows 未能安装 Go。请关闭其他安装程序，并以管理员身份重新运行 NewPC。".into())
        }
        code => Err(format!(
            "{} 官方安装程序退出码 {}，请检查网络和安装权限。",
            p.name,
            code.unwrap_or(-1)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_stable_x64_go_msi() {
        let mut version = serde_json::json!({"version":"go1.25.0","stable":true,
            "files":[{"os":"windows","arch":"amd64","kind":"installer","filename":"go1.25.0.windows-amd64.msi","sha256":"a".repeat(64)}]});
        let select = |v: &serde_json::Value| go_msi(&serde_json::to_vec(&[v]).unwrap(), None);
        assert_eq!(select(&version).unwrap().0, "go1.25.0.windows-amd64.msi");
        let feed = serde_json::to_vec(&[&version]).unwrap();
        assert!(go_msi(&feed, Some("1.24.0")).is_err());
        assert_eq!(
            go_msi(&feed, Some("1.25.0")).unwrap().0,
            "go1.25.0.windows-amd64.msi"
        );
        version["stable"] = false.into();
        assert!(select(&version).is_err());
        version["stable"] = true.into();
        version["files"][0]["filename"] = "../outside.msi".into();
        assert!(select(&version).is_err());
        assert!(source(&App {
            id: "GoLang.Go".into(),
            ..App::default()
        })
        .is_none());
    }
    #[test]
    #[ignore = "downloads a pinned Go installer without running it"]
    fn pinned_go_download() {
        let pkg = fetch("go", Some("1.26.3"), &mut |_| {}).unwrap();
        assert_eq!(pkg.0.file_name().unwrap(), "go1.26.3.windows-amd64.msi");
        assert!(pkg.0.metadata().unwrap().len() > 1_000_000);
    }
    #[test]
    #[ignore = "downloads public installers without running them"]
    fn live_downloads() {
        for key in ["rust", "go"] {
            let pkg = fetch(key, None, &mut |_| {}).unwrap();
            assert!(pkg.0.metadata().unwrap().len() > 1_000_000);
            println!("{key} SHA256 verified");
        }
    }
}
