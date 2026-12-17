#![windows_subsystem = "windows"]
mod detect;
mod http;
mod ui;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, String>;
const SERVER: &str = "https://downloads.example.invalid/newpc";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
#[derive(Deserialize, Clone)]
struct App {
    #[serde(skip)]
    installed: Option<String>,
    id: String,
    name: String,
    #[serde(default)]
    selected: bool,
    #[serde(default)]
    file: String,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    url: String,
}
fn parse(data: &[u8]) -> Result<Vec<App>> {
    let apps: Vec<App> =
        serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(data))
            .map_err(|e| e.to_string())?;
    let mut ids = std::collections::HashSet::new();
    if apps.len() > 200 {
        return Err("清单超过 200 项".into());
    }
    for p in &apps {
        if p.id.is_empty()
            || p.id.len() > 128
            || !p.id.as_bytes()[0].is_ascii_alphanumeric()
            || !p
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
            || !ids.insert(p.id.to_ascii_lowercase())
            || p.name.trim().is_empty()
            || p.name.chars().any(char::is_control)
        {
            return Err("软件名称或 ID 无效或重复".into());
        }
        if !p.file.is_empty()
            && (p.sha256.len() != 64
                || !p.sha256.bytes().all(|c| c.is_ascii_hexdigit())
                || !["exe", "msi"]
                    .iter()
                    .any(|e| p.file == format!("{}.{e}", p.sha256)))
        {
            return Err(format!("{} 文件名或校验值无效", p.name));
        }
    }
    Ok(apps)
}
fn catalog(base: &str) -> Result<Vec<App>> {
    if base.is_empty() {
        return parse(include_bytes!("../apps.json"));
    }
    let mut bytes = vec![];
    http::get(base, "apps.json", 1048576, |b| {
        bytes.extend_from_slice(b);
        Ok(())
    })?;
    parse(&bytes)
}
fn switches(id: &str) -> Option<&'static [&'static str]> {
    match id.to_ascii_lowercase().as_str() {
        "clashvergerev.clashvergerev" | "7zip.7zip" => Some(&["/S"]),
        "git.git" | "microsoft.visualstudiocode" => Some(&[
            "/SP-",
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/NOCLOSEAPPLICATIONS",
            "/NORESTARTAPPLICATIONS",
        ]),
        "google.chrome" => Some(&["/silent", "/install"]),
        _ => None,
    }
}
fn plan(p: &App) -> Result<&'static str> {
    if p.file.is_empty() {
        Ok("WinGet")
    } else if p.file.ends_with(".msi") {
        Ok("MSI")
    } else if switches(&p.id).is_some() {
        Ok("EXE")
    } else {
        Err("跳过：未适配此 EXE 的静默参数".into())
    }
}
fn download(p: &App, base: &str, report: &mut impl FnMut(String)) -> Result<PathBuf> {
    let dir = env::temp_dir().join(format!(
        "NewPC-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).map_err(err)?;
    let path = dir.join(&p.file);
    let mut file = fs::File::create_new(&path).map_err(err)?;
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut mb = usize::MAX;
    let result = http::get(base, &format!("files/{}", p.file), 1 << 31, |buf| {
        file.write_all(buf).map_err(err)?;
        hash.update(buf);
        total += buf.len();
        if total >> 20 != mb {
            mb = total >> 20;
            report(format!("已下载 {mb} MiB"))
        }
        Ok(())
    });
    drop(file);
    let check = result.and_then(|_| {
        if format!("{:x}", hash.finalize()) == p.sha256 {
            Ok(())
        } else {
            Err("SHA256 不匹配，已阻止运行".into())
        }
    });
    if check.is_err() {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }
    check.map(|_| path)
}
fn command(p: &App, path: &Path) -> Result<Command> {
    let mut cmd = match plan(p)? {
        "WinGet" => {
            let mut c = Command::new(
                PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("未找到 LOCALAPPDATA")?)
                    .join(r"Microsoft\WindowsApps\winget.exe"),
            );
            c.args([
                "install",
                "--exact",
                "--id",
                &p.id,
                "--source",
                "winget",
                "--silent",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--disable-interactivity",
            ]);
            c
        }
        "MSI" => {
            let mut c = Command::new(
                PathBuf::from(env::var_os("SystemRoot").ok_or("未找到 Windows")?)
                    .join(r"System32\msiexec.exe"),
            );
            c.arg("/i").arg(path).args(["/qn", "/norestart"]);
            c
        }
        _ => {
            let mut c = Command::new(path);
            c.args(switches(&p.id).unwrap());
            c
        }
    };
    cmd.creation_flags(0x08000000);
    Ok(cmd)
}
fn install(p: &App, base: &str, mut report: impl FnMut(String)) -> Result<String> {
    plan(p)?;
    let path = if p.file.is_empty() {
        PathBuf::new()
    } else {
        download(p, base, &mut report)?
    };
    report("正在静默安装…".into());
    let status = command(p, &path)?.status().map_err(|e| {
        if e.raw_os_error() == Some(740) {
            "需要管理员权限，请以管理员身份运行".into()
        } else {
            err(e)
        }
    })?;
    match status.code().unwrap_or(-1) {
        0 => Ok("安装程序返回成功".into()),
        3010 => Ok("完成，需重启".into()),
        1603 if p.file.ends_with(".msi") => Err("MSI 1603，请检查权限和安装日志".into()),
        code => Err(format!("退出码 {code} (0x{code:08X})")),
    }
}
fn unattended(base: &str, check: bool) -> Result<()> {
    let mut log = fs::File::create(env::temp_dir().join("NewPC-install.log")).map_err(err)?;
    let mut list = catalog(base).inspect_err(|e| {
        let _ = writeln!(log, "{e}");
    })?;
    detect::scan(&mut list);
    let mut failed = false;
    for p in list.iter().filter(|p| check || p.selected) {
        let result = if let Some(found) = &p.installed {
            Ok(format!("{found} · 跳过"))
        } else if check {
            plan(p).map(|v| format!("未检测到 · {v} 默认选中={}", p.selected))
        } else {
            install(p, base, |_| {})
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
    #[ignore = "requires test-silent.mjs"]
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
    fn args() {
        let mut p = catalog("").unwrap().remove(0);
        let get = |p: &App| {
            command(p, Path::new("C:\\test folder\\setup.msi"))
                .unwrap()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert!(get(&p).contains(&"--silent".to_string()));
        p.file = "setup.exe".into();
        assert_eq!(get(&p), ["/S"]);
        p.id = "7zip.7zip".into();
        assert_eq!(get(&p), ["/S"]);
        p.id = "Google.Chrome".into();
        assert_eq!(get(&p), ["/silent", "/install"]);
        for id in ["Git.Git", "Microsoft.VisualStudioCode"] {
            p.id = id.into();
            assert!(get(&p).contains(&"/VERYSILENT".into()));
        }
        p.id = "Other".into();
        assert!(plan(&p).is_err());
        p.file = "setup.msi".into();
        assert_eq!(
            get(&p),
            ["/i", "C:\\test folder\\setup.msi", "/qn", "/norestart"]
        );
    }
    #[test]
    fn reject_invalid() {
        assert!(parse(br#"[{"id":"--bad","name":"a"}]"#).is_err());
        assert!(parse(br#"[{"id":"X","name":"x","file":"../bad.exe"}]"#).is_err());
        assert!(catalog("http://invalid.example").is_err());
    }
}
