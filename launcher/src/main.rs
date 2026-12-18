#![windows_subsystem = "windows"]
mod catalog;
mod detect;
mod download;
mod http;
mod install;
mod installer;
mod location;
mod msi;
mod ui;
mod update;
mod winget;
use catalog::{catalog, App};
use install::{install, plan};
use std::{env, fs, io::Write, path::PathBuf};
type Result<T> = std::result::Result<T, String>;
const SERVER: &str = "https://downloads.example.invalid/newpc";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
fn unattended(base: &str, check: bool, root: &str, allow_default: bool) -> Result<()> {
    let mut log = fs::File::create(env::temp_dir().join("NewPC-install.log")).map_err(err)?;
    let mut list = catalog(base).inspect_err(|e| {
        let _ = writeln!(log, "{e}");
    })?;
    let layout = location::Layout::new(root, allow_default, &list).inspect_err(|e| {
        let _ = writeln!(log, "{e}");
    })?;
    detect::scan(&mut list);
    let mut failed = false;
    let mut batch = winget::Batch::default();
    for p in list.iter().filter(|p| check || p.selected) {
        if check && layout.root.is_some() {
            writeln!(log, "{}  计划 · {}", p.id, layout.preview(p)).map_err(err)?;
        }
        let result = if let Some(found) = &p.installed {
            Ok(format!("{found} · 跳过"))
        } else if check {
            let method = match plan(p) {
                "EXE" => "EXE，下载校验后识别安装器",
                "WinGet" if !winget::available() => "WinGet 未找到，安装时尝试补装",
                other => other,
            };
            Ok(format!("未检测到 · {method} 默认选中={}", p.selected))
        } else {
            install(p, base, &mut batch, &layout, |msg| {
                if !msg.starts_with("已下载") {
                    let _ = writeln!(log, "{}  {msg}", p.id);
                }
            })
        };
        failed |= result.is_err();
        writeln!(
            log,
            "{}  {}",
            p.id,
            result.unwrap_or_else(|e| format!("失败 {e}"))
        )
        .map_err(err)?;
    }
    if failed {
        Err("部分软件未安装".into())
    } else {
        Ok(())
    }
}
fn main() {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        None => ui::run(),
        Some(flag @ ("--silent" | "--check")) => {
            let mut root = String::new();
            let mut allow = false;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--root" if root.is_empty() => {
                        root = args.next().unwrap_or_default();
                        if root.trim().is_empty() {
                            std::process::exit(2)
                        }
                    }
                    "--allow-default" if !allow => allow = true,
                    _ => std::process::exit(2),
                }
            }
            if allow && root.is_empty() {
                std::process::exit(2)
            }
            if unattended(SERVER, flag == "--check", &root, allow).is_err() {
                std::process::exit(1)
            }
        }
        _ => std::process::exit(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires tests/silent.mjs"]
    fn fixture() {
        let port = env::var("FIXTURE_PORT").unwrap().parse::<u16>().unwrap();
        let result = unattended(
            &format!("http://127.0.0.1:{port}"),
            env::var("FIXTURE_FLAG").unwrap() == "--check",
            &env::var("FIXTURE_ROOT").unwrap_or_default(),
            false,
        );
        assert_eq!(
            result.is_ok(),
            env::var("FIXTURE_EXPECT").unwrap() == "success"
        );
    }
    #[test]
    fn reject_invalid() {
        assert!(catalog::parse(br#"[{"id":"--bad","name":"a"}]"#).is_err());
        assert!(catalog::parse(br#"[{"id":"X","name":"x","file":"../bad.exe"}]"#).is_err());
        assert!(catalog("http://invalid.example").is_err());
    }
}
