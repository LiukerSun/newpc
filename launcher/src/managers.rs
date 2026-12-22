//! Local version managers. Inventory is read from disk/registry without
//! invoking tools on PATH. Only selectors previously found in a manager's
//! own installation tree can be used for a switch.
use crate::{
    detect,
    dev::{self, children, folder},
    err, versions, wide, App, Result,
};
use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};
use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Nvm2,
    Nvm,
    Pyenv,
    Rustup,
}

#[derive(Clone)]
pub(crate) struct Manager {
    kind: Kind,
    bin: PathBuf,
    root: PathBuf,
    pub current: Option<String>,
    slots: Vec<(String, String)>,
}

fn nvm_preference(name: &str) -> String {
    detect::value(
        HKEY_CURRENT_USER,
        &wide(r"Software\Author Software\Preferences\nvm"),
        name,
    )
}

pub fn find(key: &str) -> Option<Manager> {
    let home = folder("USERPROFILE");
    let (kind, bin, root) = match key {
        "node" => {
            let base = folder("LOCALAPPDATA").map(|p| p.join(r"Author Software\nvm"));
            if let Some(dir) = base.filter(|d| d.join("nvm.exe").is_file()) {
                (Kind::Nvm2, dir.join("nvm.exe"), dir.join("installs"))
            } else {
                let dir = [
                    folder("NVM_HOME"),
                    folder("APPDATA").map(|p| p.join("nvm")),
                    folder("LOCALAPPDATA").map(|p| p.join("nvm")),
                ]
                .into_iter()
                .flatten()
                .find(|dir| dir.join("nvm.exe").is_file())?;
                (Kind::Nvm, dir.join("nvm.exe"), dir)
            }
        }
        "python" => {
            let root = [
                folder("PYENV_ROOT"),
                folder("PYENV_HOME"),
                folder("PYENV"),
                home.map(|p| p.join(r".pyenv\pyenv-win")),
            ]
            .into_iter()
            .flatten()
            .find(|dir| dir.join(r"bin\pyenv.bat").is_file())?;
            (Kind::Pyenv, root.join(r"bin\pyenv.bat"), root)
        }
        "rust" => (
            Kind::Rustup,
            dev::rustup()?,
            folder("RUSTUP_HOME").or_else(|| home.map(|p| p.join(".rustup")))?,
        ),
        _ => return None,
    };
    Some(Manager {
        kind,
        bin,
        root,
        current: None,
        slots: vec![],
    })
}

impl Manager {
    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Nvm | Kind::Nvm2 => "NVM",
            Kind::Pyenv => "pyenv-win",
            Kind::Rustup => "rustup",
        }
    }
    fn configured(&self) -> Option<String> {
        match self.kind {
            Kind::Nvm2 => {
                // Don't report the setting from an unrelated NVM installation.
                if !self
                    .root
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&nvm_preference("InstallRoot"))
                {
                    return None;
                }
                Some(
                    nvm_preference("ActiveVersion")
                        .trim_start_matches('v')
                        .into(),
                )
            }
            Kind::Nvm => {
                let link = folder("NVM_SYMLINK").or_else(|| {
                    fs::read_to_string(self.root.join("settings.txt"))
                        .ok()?
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("path:").map(|p| PathBuf::from(p.trim()))
                        })
                        .filter(|p| p.is_absolute())
                })?;
                let path = link.canonicalize().ok()?;
                if path.parent()? != self.root.canonicalize().ok()? {
                    return None;
                }
                Some(path.file_name()?.to_str()?.trim_start_matches('v').into())
            }
            Kind::Pyenv => Some(
                fs::read_to_string(self.root.join("version"))
                    .ok()?
                    .trim_start_matches('\u{feff}')
                    .split_whitespace()
                    .next()?
                    .into(),
            ),
            Kind::Rustup => fs::read_to_string(self.root.join("settings.toml"))
                .ok()?
                .lines()
                .find_map(|line| {
                    let (key, name) = line.split_once('=')?;
                    (key.trim() == "default_toolchain")
                        .then(|| name.trim().trim_matches('"').to_string())
                }),
        }
    }
    pub fn inventory(&mut self, key: &str, found: &mut Vec<String>) {
        let selected = self.configured();
        let dir = match self.kind {
            Kind::Pyenv => self.root.join("versions"),
            Kind::Rustup => self.root.join("toolchains"),
            _ => self.root.clone(),
        };
        for path in children(&dir) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let mut versions = Vec::new();
            let rust = self.kind == Kind::Rustup;
            let bin = if rust { path.join("bin") } else { path.clone() };
            dev::inspect(key, &bin, &mut versions);
            let Some(v) = versions.first().filter(|v| versions::numeric(v)) else {
                continue;
            };
            // Preserve the full Rust channel+host name (stable is an alias).
            // A raw directory name must never become an option or a path.
            let selector = if rust {
                if !valid_toolchain(name, v) {
                    continue;
                }
                name
            } else {
                if name.trim_start_matches('v') != v {
                    continue;
                }
                v.as_str()
            };
            if selected.as_deref() == Some(selector) {
                self.current = Some(v.clone());
            }
            self.slots.push((v.clone(), selector.into()));
            found.push(v.clone());
        }
    }
    pub fn manages(&self, v: &str) -> bool {
        self.slots.iter().any(|(n, _)| n == v)
    }
    fn command(&self) -> Command {
        let mut c = Command::new(&self.bin);
        c.creation_flags(0x08000000);
        if let Some(dir) = self.bin.parent() {
            c.current_dir(dir);
        }
        c
    }
    pub fn install(&self, v: &str) -> Result<Command> {
        if !versions::numeric(v) {
            return Err("版本号无效".into());
        }
        let mut c = self.command();
        match self.kind {
            Kind::Nvm2 => c.args(["install", "version", v]),
            Kind::Nvm | Kind::Pyenv => c.args(["install", v]),
            Kind::Rustup => c.args(rustup_args(v)),
        };
        Ok(c)
    }
    pub fn python_releases(&self) -> Result<Vec<String>> {
        if self.kind != Kind::Pyenv {
            return Err("未找到 pyenv-win".into());
        }
        let out = self
            .command()
            .args(["install", "-l"])
            .output()
            .map_err(err)?;
        if !out.status.success() {
            return Err("pyenv-win 未能读取可用版本".into());
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| versions::numeric(line))
            .map(String::from)
            .collect())
    }
    fn activate(&self, v: &str) -> Result<()> {
        let (_, selector) = self
            .slots
            .iter()
            .find(|(n, _)| n == v)
            .ok_or("该版本未由版本管理器安装，请重新检测")?;
        if self.current.as_deref() == Some(v) {
            return Ok(());
        }
        let mut cmd = self.command();
        match self.kind {
            Kind::Nvm2 => cmd.args(["use", selector, "--no-install"]),
            Kind::Nvm => cmd.args(["use", selector]),
            Kind::Pyenv => cmd.args(["global", selector]),
            Kind::Rustup => cmd.args(["default", selector]),
        };
        run(&mut cmd).map_err(|e| format!("{} 切换失败。{e}", self.name()))?;
        if self.kind == Kind::Pyenv {
            run(self.command().arg("rehash"))
                .map_err(|e| format!("pyenv-win 已执行切换，但刷新命令入口失败。{e}"))?;
        }
        Ok(())
    }
}

fn run(cmd: &mut Command) -> Result<()> {
    let out = cmd.output().map_err(err)?;
    if out.status.success() {
        return Ok(());
    }
    let msg = if out.stderr.is_empty() {
        out.stdout
    } else {
        out.stderr
    };
    Err(format!(
        "退出码 {}  {}",
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&msg)
            .trim()
            .chars()
            .take(360)
            .collect::<String>()
    ))
}

fn valid_toolchain(name: &str, v: &str) -> bool {
    let Some((channel, host)) = name.split_once('-') else {
        return false;
    };
    (channel == v || channel == "stable")
        && !host.is_empty()
        && host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn rustup_args(v: &str) -> Vec<String> {
    [
        "toolchain",
        "install",
        &format!("{v}-x86_64-pc-windows-gnu"),
        "--profile",
        "default",
        "--no-self-update",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

// Recheck both the manager and the installation after the confirmation
// dialog. Never use a stale selection to install another runtime.
pub fn switch(p: &mut App, v: &str) -> Result<String> {
    let tool = p.tool.ok_or("仅支持内置开发环境")?;
    let old = p.manager.clone().ok_or("未检测到版本管理器")?;
    if !versions::numeric(v) || !old.manages(v) {
        return Err("仅可切换至管理器中已安装的版本".into());
    }
    dev::detect(p, tool);
    let now = p
        .manager
        .as_ref()
        .filter(|m| m.kind == old.kind && m.bin == old.bin && m.root == old.root)
        .ok_or("版本管理器已变化，请重新选择")?;
    let result = now.activate(v);
    dev::detect(p, tool);
    result?;
    if p.active() != Some(v) {
        return Err(format!(
            "已执行切换，但复检未确认 {} 的默认版本为 {v}。请检查管理器设置或权限。",
            p.name
        ));
    }
    versions::apply(p, None)?;
    dev::detect(p, tool);
    Ok(format!("{} 默认版本已切换到 {v}，请重新打开终端。", p.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the isolated managers created by tests/silent.mjs"]
    fn isolated_switches() {
        let root = folder("FIXTURE_MANAGERS").unwrap();
        assert_eq!(folder("USERPROFILE"), Some(root.clone()));
        let check = |key: &str| {
            let mut p = dev::pick(key).unwrap().remove(0);
            let tool = p.tool.unwrap();
            dev::detect(&mut p, tool);
            assert!(p.manager.as_ref().unwrap().bin.starts_with(&root));
            p
        };
        let mut node = check("node");
        if node.manager.as_ref().unwrap().kind == Kind::Nvm2 {
            // A fake manager that returns success but leaves its default
            // unchanged must not produce a success message.
            assert!(switch(&mut node, "22.12.0")
                .unwrap_err()
                .contains("复检未确认"));
            return;
        }
        assert_eq!(node.active(), Some("22.12.0"));
        switch(&mut node, "20.12.1").unwrap();
        assert_eq!(node.local_version(), Some("20.12.1"));
        let mut py = check("python");
        assert_eq!(py.active(), Some("3.13.5"));
        assert_eq!(
            versions::available(py.tool.unwrap()).unwrap(),
            ["3.13.5", "3.12.3"]
        );
        assert!(switch(&mut py, "3.14.1").is_err());
        assert!(switch(&mut py, "3.12.3 --help").is_err());
        switch(&mut py, "3.12.3").unwrap();
        assert_eq!(py.active(), Some("3.12.3"));
        assert_eq!(py.local_status(), "已安装 3.12.3");
        let mut rust = check("rust");
        assert_eq!(rust.active(), Some("1.100.1"));
        switch(&mut rust, "1.98.1").unwrap();
        assert_eq!(rust.active(), Some("1.98.1"));
        assert!(rust.target.is_none());
        assert!(switch(&mut App::default(), "1.98.1").is_err());
    }
    #[test]
    fn rustup_adds_the_requested_toolchain() {
        assert_eq!(
            rustup_args("1.99.0"),
            [
                "toolchain",
                "install",
                "1.99.0-x86_64-pc-windows-gnu",
                "--profile",
                "default",
                "--no-self-update"
            ]
        );
        assert!(valid_toolchain("stable-x86_64-pc-windows-gnu", "1.99.0"));
        assert!(!valid_toolchain("--help", "1.99.0"));
        assert!(!valid_toolchain("stable-../../other", "1.99.0"));
    }
}
