#![windows_subsystem = "windows"]
mod catalog;
mod detect;
mod download;
mod http;
mod install;
mod installer;
mod ui;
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
fn unattended(base: &str, check: bool) -> Result<()> {
    let mut log = fs::File::create(env::temp_dir().join("NewPC-install.log")).map_err(err)?;
    let mut list = catalog(base).inspect_err(|e| {
        let _ = writeln!(log, "{e}");
    })?;
    detect::scan(&mut list);
    let mut failed = false;
    let mut batch = winget::Batch::default();
    for p in list.iter().filter(|p| check || p.selected) {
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
            install(p, base, &mut batch, |msg| {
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
    match env::args().nth(1).as_deref() {
        None => ui::run(),
        Some(flag @ ("--silent" | "--check")) => {
            if unattended(SERVER, flag == "--check").is_err() {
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
