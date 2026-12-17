use crate::{download::download, err, installer, winget, App, Result};
use std::{
    env,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn plan(p: &App) -> &'static str {
    if p.file.is_empty() {
        "WinGet"
    } else if p.file.ends_with(".msi") {
        "MSI"
    } else {
        "EXE"
    }
}

fn msi(path: &Path) -> Result<Command> {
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
    mut report: impl FnMut(String),
) -> Result<String> {
    let (mut cmd, method) = if p.file.is_empty() {
        batch.prepare(&mut report)?;
        (winget::command(&p.id)?, "WinGet")
    } else {
        let path = download(p, base, &mut report)?;
        if p.file.ends_with(".msi") {
            (msi(&path)?, "MSI")
        } else {
            let kind = installer::detect(&path, &p.id)?;
            let mut c = Command::new(path);
            c.args(kind.args());
            (c, kind.label())
        }
    };
    report(format!("正在静默安装 · {method}"));
    let status = cmd.creation_flags(0x08000000).status().map_err(|e| {
        if e.raw_os_error() == Some(740) {
            "需要管理员权限，请以管理员身份运行".into()
        } else {
            err(e)
        }
    })?;
    match status.code().unwrap_or(-1) {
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
    fn args() {
        assert!(winget::command("Git.Git")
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
