use crate::{download::download, err, App, Result};
use std::{
    env,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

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
pub(crate) fn plan(p: &App) -> Result<&'static str> {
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
pub(crate) fn install(p: &App, base: &str, mut report: impl FnMut(String)) -> Result<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::catalog;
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
}
