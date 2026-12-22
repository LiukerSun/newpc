use crate::{err, App, Result};
use std::{
    env,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn binary() -> Result<PathBuf> {
    Ok(
        PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("找不到 LOCALAPPDATA")?)
            .join(r"Microsoft\WindowsApps\winget.exe"),
    )
}

pub(crate) fn available() -> bool {
    binary().is_ok_and(|file| file.is_file())
}

pub(crate) fn versions(id: &str) -> Result<Vec<String>> {
    let output = Command::new(binary()?)
        .args([
            "show",
            "--id",
            id,
            "--exact",
            "--versions",
            "--source",
            "winget",
            "--disable-interactivity",
        ])
        .creation_flags(0x08000000)
        .output()
        .map_err(err)?;
    if !output.status.success() {
        return Err(format!("无法读取 {id} 版本列表"));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|v| crate::versions::numeric(v))
        .map(String::from)
        .collect())
}

// Run only the bundled, fixed commands. Catalog values never enter PowerShell.
fn bootstrap() -> Result<()> {
    let shell = PathBuf::from(env::var_os("SystemRoot").ok_or("找不到 Windows")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child = Command::new(shell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("winget.ps1"),
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(err)? {
            return match status.code() {
                Some(0) if available() => Ok(()),
                Some(10) => Err("系统不支持 WinGet 或版本过旧".into()),
                Some(11) => Err("微软 App Installer 或依赖包下载失败。请检查 GitHub 连接或在 Microsoft Store 更新应用安装程序。".into()),
                Some(12) => Err("Windows 未能部署 App Installer。请关闭正在使用它的窗口，或在 Microsoft Store 更新应用安装程序。".into()),
                Some(13) => Err("请在 Windows 的「应用执行别名」中启用 winget.exe，然后重试。".into()),
                Some(14) => Err("微软安装包的 SHA256 不匹配，已阻止安装。请检查网络后重试。".into()),
                Some(15) => Err("无法解压 WinGet 依赖包，请检查临时目录和可用磁盘空间。".into()),
                code => Err(format!("WinGet 补装失败，退出码 {code:?}")),
            };
        }
        if start.elapsed() > Duration::from_secs(600) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("WinGet 补装超时".into());
        }
        thread::sleep(Duration::from_millis(300));
    }
}

#[derive(Default)]
pub(crate) struct Batch {
    attempted: Option<Result<()>>,
}
impl Batch {
    fn ensure(&mut self, present: bool, setup: impl FnOnce() -> Result<()>) -> Result<()> {
        if present {
            return Ok(());
        }
        self.attempted.get_or_insert_with(setup).clone()
    }
    pub(crate) fn prepare(&mut self, report: &mut impl FnMut(String)) -> Result<()> {
        self.ensure(available(), || {
            report("正在准备 WinGet，首次下载微软组件可能需要几分钟…".into());
            bootstrap()
        })
    }
}
pub(crate) fn command(p: &App) -> Result<Command> {
    let mut c = Command::new(binary()?);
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
    if p.tool.is_some() {
        if let Some(v) = &p.target {
            c.args(["--version", v]);
        } else {
            c.arg("--no-upgrade");
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_bootstrap_once_per_batch() {
        let mut batch = Batch::default();
        assert!(batch.ensure(true, || panic!()).is_ok());
        assert!(batch.ensure(false, || Err("offline".into())).is_err());
        assert_eq!(batch.ensure(false, || panic!()).unwrap_err(), "offline");
        assert!(batch.ensure(true, || panic!()).is_ok());
        assert!(Batch::default().ensure(false, || Ok(())).is_ok());
    }
}
