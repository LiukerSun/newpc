#![windows_subsystem = "windows"]
mod catalog;
mod detect;
mod dev;
mod download;
mod http;
mod install;
mod installer;
mod java;
mod location;
mod managers;
mod msi;
mod official;
mod setup;
mod ui;
mod update;
mod versions;
mod winget;
use catalog::{catalog, App};
use install::{install, plan};
use std::{env, fs, io::Write, path::PathBuf};
type Result<T> = std::result::Result<T, String>;
// Trust the endpoint selected by the publisher, never a file next to a downloaded EXE.
const SERVER: &str = env!("NEWPC_COMPILED_SERVER");
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
fn unattended(
    base: &str,
    check: bool,
    root: &str,
    allow_default: bool,
    tools: Option<Vec<App>>,
) -> Result<()> {
    let mut log = fs::File::create(env::temp_dir().join("NewPC-install.log")).map_err(err)?;
    let mut list = tools.map_or_else(|| catalog(base), Ok).inspect_err(|e| {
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
            if let Some(tool) = p.tool {
                Ok(format!(
                    "{} · {} · {method}",
                    tool.detail(p),
                    p.local_status()
                ))
            } else {
                Ok(format!("未检测到 · {method} 默认选中={}", p.selected))
            }
        } else {
            install(p, base, &mut batch, &layout, |msg| {
                if !msg.starts_with("已下载") {
                    let _ = writeln!(log, "{}  {msg}", versions::label(p));
                }
            })
            .and_then(|msg| {
                let (Some(tool), Some(target)) = (p.tool, &p.target) else {
                    return Ok(msg);
                };
                let mut scanned = p.clone();
                dev::detect(&mut scanned, tool);
                match scanned.installed {
                    Some(status) => Ok(format!("{msg} · 复检 {status}")),
                    None => Err(format!(
                        "{msg} · 复检未找到目标版本 {target}，请重新检测或检查安装目录"
                    )),
                }
            })
        };
        failed |= result.is_err();
        writeln!(
            log,
            "{}  {}",
            versions::label(p),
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
        None => {
            let installer = env::current_exe().is_ok_and(|p| {
                p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("NewPCSetup.exe"))
            });
            ui::run(installer.then_some(false))
        }
        Some("--version" | "-V") if args.next().is_none() => {
            let _ = writeln!(
                std::io::stdout(),
                "NewPC {} · Windows x64",
                update::current()
            );
        }
        Some("--install") if args.next().is_none() => ui::run(Some(false)),
        Some("--uninstall") if args.next().is_none() && setup::installed() => ui::run(Some(true)),
        Some("--switch-java") => {
            let Some(v) = args.next().filter(|_| args.next().is_none()) else {
                std::process::exit(2)
            };
            match java::select(&v) {
                Ok(msg) => {
                    let _ = writeln!(std::io::stdout(), "{msg}");
                }
                Err(msg) => {
                    let _ = writeln!(std::io::stderr(), "{msg}");
                    std::process::exit(1)
                }
            }
        }
        Some("--set-java-machine") => {
            let target = args.next().unwrap_or_default();
            if args.next().is_some() || java::elevated(&target).is_err() {
                std::process::exit(1)
            }
        }
        Some(flag @ ("--silent" | "--check")) => {
            let mut root = String::new();
            let mut allow = false;
            let mut tools = None;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--dev" if tools.is_none() => {
                        tools = Some(
                            dev::pick(&args.next().unwrap_or_default())
                                .unwrap_or_else(|| std::process::exit(2)),
                        );
                    }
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
            if allow && root.is_empty() || tools.is_some() && !root.is_empty() {
                std::process::exit(2)
            }
            if unattended(SERVER, flag == "--check", &root, allow, tools).is_err() {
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
            None,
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
