use crate::{
    download::download,
    err, installer,
    location::{self, Layout},
    msi::directory_property,
    official, winget, App, Result,
};
use std::{
    env,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn plan(p: &App) -> &'static str {
    if let Some(source) = official::source(p) {
        source
    } else if p.file.is_empty() {
        "WinGet"
    } else if p.file.ends_with(".msix") {
        "MSIX"
    } else if p.file.ends_with(".msi") {
        "MSI"
    } else {
        "EXE"
    }
}

pub(crate) fn powershell(script: &str) -> Result<Command> {
    let mut cmd = Command::new(
        PathBuf::from(env::var_os("SystemRoot").ok_or("未找到 Windows")?)
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    cmd.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]);
    cmd.creation_flags(0x08000000);
    Ok(cmd)
}

pub(crate) fn msi(path: &Path) -> Result<Command> {
    let mut c = Command::new(
        PathBuf::from(env::var_os("SystemRoot").ok_or("未找到 Windows")?)
            .join(r"System32\msiexec.exe"),
    );
    c.arg("/i").arg(path).args(["/qn", "/norestart"]);
    Ok(c)
}

pub(crate) fn install(
    p: &App,
    base: &str,
    batch: &mut winget::Batch,
    layout: &Layout,
    mut report: impl FnMut(String),
) -> Result<String> {
    if official::source(p).is_some() {
        return official::install(p, &mut report);
    }
    let mut dest = layout.destination(p)?;
    let (mut cmd, method) = if p.file.is_empty() {
        batch.prepare(&mut report)?;
        let mut c = winget::command(p)?;
        if let Some(path) = dest {
            c.arg("--location").arg(path);
        }
        (c, "WinGet")
    } else {
        let path = download(p, base, &mut report)?;
        if p.file.ends_with(".msix") {
            report("正在安装 MSIX · Windows 默认目录".into());
            let output = powershell(include_str!("msix.ps1"))?
                .env("NEWPC_MSIX", &path)
                .output();
            let _ = std::fs::remove_file(&path);
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
            let result = output.map_err(err)?;
            if !result.status.success() {
                return Err(format!(
                    "MSIX 安装失败：{}",
                    String::from_utf8_lossy(&result.stderr).trim()
                ));
            }
            return Ok("MSIX 安装完成".into());
        } else if p.file.ends_with(".msi") {
            let mut c = msi(&path)?;
            if let Some(target) = dest {
                if let Some(key) = directory_property(&path) {
                    c.raw_arg(format!(r#"{}="{}""#, key, target.display()));
                } else if layout.allow_default {
                    dest = None
                } else {
                    return Err("跳过：MSI 未找到支持的安装目录属性".into());
                }
            }
            (c, "MSI")
        } else {
            let kind = installer::detect(&path, &p.id)?;
            let mut c = Command::new(path);
            c.args(kind.args());
            if let Some(target) = dest {
                use installer::Installer::*;
                let dir = target.display();
                match kind {
                    Inno => c.raw_arg(format!(r#"/DIR="{dir}""#)),
                    // NSIS parses the entire unquoted remainder of the command line.
                    Nsis => c.raw_arg(format!("/D={dir}")),
                    SevenZip => c.raw_arg(format!(r#"/D="{dir}""#)),
                    Chrome => return Err("Chrome 不支持指定安装目录".into()),
                };
            }
            (c, kind.label())
        }
    };
    if let Some(path) = dest {
        location::prepare(path)?
    }
    let destination = dest
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "厂商默认目录".into());
    report(format!("正在静默安装 · {method} · {destination}"));
    let status = cmd.creation_flags(0x08000000).status().map_err(|e| {
        if e.raw_os_error() == Some(740) {
            "需要管理员权限，请以管理员身份运行".into()
        } else {
            err(e)
        }
    })?;
    match status.code().unwrap_or(-1) {
        0 if dest.is_some_and(|path| {
            !path
                .read_dir()
                .is_ok_and(|mut d| matches!(d.next(), Some(Ok(_))))
        }) =>
        {
            Err(format!(
                "安装返回成功，但未在目标目录发现文件：{destination}"
            ))
        }
        0 if dest.is_none() && layout.root.is_some() => Ok("已使用厂商默认目录".into()),
        0 => Ok(format!("安装程序返回成功 · {method}")),
        3010 => Ok("完成，需重启".into()),
        1603 if p.file.ends_with(".msi") => Err("MSI 1603，请检查权限和安装日志".into()),
        code => Err(format!("{method} 退出码 {code} (0x{code:08X})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use installer::Installer;
    #[test]
    fn msix_plan() {
        let mut app = crate::catalog("").unwrap().remove(0);
        app.file = format!("{}.msix", "a".repeat(64));
        assert_eq!(plan(&app), "MSIX");
    }
    #[test]
    fn args() {
        assert!(winget::command(&App {
            id: "Git.Git".into(),
            ..Default::default()
        })
        .unwrap()
        .get_args()
        .any(|s| s == "--silent"));
        assert_eq!(Installer::Nsis.args(), ["/S"]);
        assert_eq!(Installer::SevenZip.args(), ["/S"]);
        assert_eq!(Installer::Chrome.args(), ["/silent", "/install"]);
        assert!(Installer::Inno.args().contains(&"/VERYSILENT"));
        let command = msi(Path::new(r"C:\test folder\setup.msi")).unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["/i", r"C:\test folder\setup.msi", "/qn", "/norestart"]
        );
    }
}
