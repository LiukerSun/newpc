use crate::{err, Result};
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
                Some(11) => Err("无法从官方 PowerShell Gallery 获取 WinGet 模块".into()),
                Some(12) => Err("官方 WinGet 修复失败，请检查网络、权限及系统策略".into()),
                Some(13) => Err("WinGet 应用执行别名不可用".into()),
                code => Err(format!("WinGet 补装失败，退出码 {code:?}")),
            };
        }
        if start.elapsed() > Duration::from_secs(300) {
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
            report("正在为当前用户注册或安装 WinGet…".into());
            bootstrap()
        })
    }
}
pub(crate) fn command(id: &str) -> Result<Command> {
    let mut c = Command::new(binary()?);
    c.args([
        "install",
        "--exact",
        "--id",
        id,
        "--source",
        "winget",
        "--silent",
        "--accept-source-agreements",
        "--accept-package-agreements",
        "--disable-interactivity",
    ]);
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
