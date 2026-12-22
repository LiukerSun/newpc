//! Only the six built-in tools may select versions. Package names and switches
//! are never taken from the version feed or the remote software catalog.
use crate::managers;
use crate::{dev::Tool, official, winget, App, Result};

fn packages(key: &str) -> &'static [&'static str] {
    match key {
        "python" => &[
            "Python.Python.3.14",
            "Python.Python.3.13",
            "Python.Python.3.12",
            "Python.Python.3.11",
            "Python.Python.3.10",
            "Python.Python.3.9",
            "Python.Python.3.8",
            "Python.Python.3.15",
        ],
        "java" => &[
            "Microsoft.OpenJDK.21",
            "Microsoft.OpenJDK.25",
            "Microsoft.OpenJDK.17",
            "Microsoft.OpenJDK.11",
        ],
        "dotnet" => &[
            "Microsoft.DotNet.SDK.10",
            "Microsoft.DotNet.SDK.9",
            "Microsoft.DotNet.SDK.8",
            "Microsoft.DotNet.SDK.7",
            "Microsoft.DotNet.SDK.6",
            "Microsoft.DotNet.SDK.11",
        ],
        "node" => &[
            "OpenJS.NodeJS.LTS",
            "OpenJS.NodeJS.24",
            "OpenJS.NodeJS.22",
            "OpenJS.NodeJS.20",
            "OpenJS.NodeJS.18",
            "OpenJS.NodeJS.16",
        ],
        _ => &[],
    }
}

pub fn numeric(v: &str) -> bool {
    (2..=4).contains(&v.split('.').count())
        && v.split('.').all(|part| {
            (1..=5).contains(&part.len())
                && part.bytes().all(|c| c.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
        })
}

pub fn sort(list: &mut Vec<String>) {
    list.sort_by_cached_key(|v| {
        std::cmp::Reverse(
            v.split('.')
                .filter_map(|part| part.parse::<u32>().ok())
                .collect::<Vec<_>>(),
        )
    });
    list.dedup();
}

pub fn package(t: &Tool, v: &str) -> Option<&'static str> {
    if !numeric(v) {
        return None;
    }
    let count = v.split('.').count();
    // Go releases starting with 1.21 include an explicit patch number.
    let legacy_go = t.key == "go" && count == 2 && v.split('.').nth(1)?.parse::<u32>().ok()? < 21;
    if !(count == 3 || t.key == "java" && count == 4 || legacy_go) {
        return None;
    }
    let major = v.split('.').next()?;
    match t.key {
        "go" | "rust" => (major == "1").then_some(t.id),
        "node" if matches!(major, "16" | "18" | "20" | "22" | "24") => packages(t.key)
            .iter()
            .copied()
            .find(|s| s.rsplit('.').next() == Some(major)),
        "node" => {
            let line = major.parse::<u32>().ok()?;
            (line >= 26 && line % 2 == 0).then_some(t.id)
        }
        "java" | "dotnet" => packages(t.key)
            .iter()
            .copied()
            .find(|s| s.rsplit('.').next() == Some(major)),
        "python" => packages(t.key)
            .iter()
            .copied()
            .find(|s| s.strip_prefix("Python.Python.") == v.rsplit_once('.').map(|p| p.0)),
        _ => None,
    }
}

pub fn apply(p: &mut App, version: Option<&str>) -> Result<()> {
    let t = p.tool.ok_or("仅开发环境可选择版本")?;
    let id = match version {
        None => t.id,
        Some(v) => package(t, v).ok_or("请输入受支持的完整版本号，或从下方列表选择")?,
    };
    p.id = id.into();
    p.target = version.map(String::from);
    Ok(())
}

pub fn label(p: &App) -> String {
    match &p.target {
        Some(v) => format!("{}@{v}", p.id),
        None if p.tool.is_some_and(|t| t.key == "java") && p.installed.is_some() => {
            "Java JDK".into()
        }
        None => p.id.clone(),
    }
}

pub fn available(t: &Tool) -> Result<Vec<String>> {
    let manager = managers::find(t.key);
    let mut list = match t.key {
        "go" => official::go_versions()?,
        "rust" => {
            let data = official::metadata(
                "https://api.github.com",
                "repos/rust-lang/rust/releases?per_page=100",
            )?;
            let releases: Vec<serde_json::Value> =
                serde_json::from_slice(&data).map_err(|_| "Rust 发布记录不可用")?;
            releases
                .iter()
                .filter(|r| r["prerelease"] == false && r["draft"] == false)
                .filter_map(|r| r["tag_name"].as_str().map(String::from))
                .collect()
        }
        "python" if manager.is_some() => manager.unwrap().python_releases()?,
        "node" if manager.is_some() => {
            let data = official::metadata("https://nodejs.org", "dist/index.json")?;
            let releases: Vec<serde_json::Value> =
                serde_json::from_slice(&data).map_err(|_| "Node.js 版本清单不可用")?;
            releases
                .iter()
                .filter(|r| {
                    r["files"]
                        .as_array()
                        .is_some_and(|files| files.iter().any(|f| f == "win-x64-zip"))
                })
                .filter_map(|r| r["version"].as_str()?.strip_prefix('v').map(String::from))
                .collect()
        }
        _ => {
            if !winget::available() {
                return Err("尚未安装 WinGet，可输入完整版本号，安装时补装 WinGet".into());
            }
            let mut values = Vec::new();
            for id in packages(t.key) {
                if let Ok(releases) = winget::versions(id) {
                    values.extend(releases.into_iter().filter(|v| package(t, v) == Some(id)));
                }
            }
            values
        }
    };
    list.retain(|v| package(t, v).is_some());
    sort(&mut list);
    if list.is_empty() {
        Err("未获取到版本，请检查网络或手动输入版本号".into())
    } else {
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev;
    #[test]
    fn pin_validation_and_order() {
        let mut list = vec![
            "1.9.0".into(),
            "1.100.1".into(),
            "1.9.0".into(),
            "1.10.1".into(),
        ];
        sort(&mut list);
        assert_eq!(list, ["1.100.1", "1.10.1", "1.9.0"]);
        for bad in [
            "go@latest",
            "go@1.26",
            "go@1.26.0,go",
            "rust@1.82.0 --force",
            "rust@../2",
            "python@3.11",
            "go@",
            "go@1..0",
            "java@7.0.1",
            "go@1.22.2,go@1.21.0",
        ] {
            assert!(dev::pick(bad).is_none(), "{bad}");
        }
        for (input, id, version) in [
            ("python@3.12.5", "Python.Python.3.12", "3.12.5"),
            ("java@17.0.13.11", "Microsoft.OpenJDK.17", "17.0.13.11"),
            ("dotnet@8.0.404", "Microsoft.DotNet.SDK.8", "8.0.404"),
            ("node@22.12.0", "OpenJS.NodeJS.22", "22.12.0"),
        ] {
            let p = dev::pick(input).unwrap().remove(0);
            assert_eq!(p.id, id);
            let cmd = winget::command(&p).unwrap();
            let args = cmd.get_args().collect::<Vec<_>>();
            assert!(args.windows(2).any(|a| a == ["--version", version]));
            assert!(!args.iter().any(|s| *s == "--no-upgrade"));
        }
    }
    #[test]
    #[ignore = "checks live vendor and WinGet version listings without installing"]
    fn live_lists() {
        for t in dev::TOOLS {
            let releases = available(t).unwrap_or_else(|e| panic!("{}: {e}", t.key));
            println!(
                "{}: {} versions, newest {}",
                t.key,
                releases.len(),
                releases[0]
            );
        }
    }
}
