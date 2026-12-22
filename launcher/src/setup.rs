//! NewPC itself installs per user. A portable copy never becomes an uninstaller
//! just because another copy is registered. Only remove files we created.
use crate::{err, install::powershell, update, Result};
use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::{self, Command},
    ptr::null_mut,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::UI::Shell::{SHGetFolderPathW, CSIDL_LOCAL_APPDATA, CSIDL_PROGRAMS};
use winreg::{enums::*, RegKey};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NewPC";

fn folder(id: u32) -> Result<PathBuf> {
    let mut buf = [0u16; 260];
    if unsafe { SHGetFolderPathW(null_mut(), id as i32, null_mut(), 0, buf.as_mut_ptr()) } != 0 {
        return Err("无法定位当前用户的系统目录".into());
    }
    let n = buf.iter().position(|c| *c == 0).ok_or("用户目录过长")?;
    let path = PathBuf::from(String::from_utf16(&buf[..n]).map_err(|_| "目录编码无效")?);
    if !path.is_absolute() {
        return Err("用户目录无效".into());
    }
    Ok(path)
}

struct Layout {
    exe: PathBuf,
    shortcut: PathBuf,
    key: String,
}

impl Layout {
    fn user() -> Result<Self> {
        Ok(Self {
            exe: folder(CSIDL_LOCAL_APPDATA)?.join(r"Programs\NewPC\NewPC.exe"),
            shortcut: folder(CSIDL_PROGRAMS)?.join("NewPC.lnk"),
            key: UNINSTALL.into(),
        })
    }
    fn running(&self) -> bool {
        env::current_exe().is_ok_and(|p| self.is_target(&p))
    }
    fn is_target(&self, path: &Path) -> bool {
        if path.as_os_str().eq_ignore_ascii_case(self.exe.as_os_str()) {
            return true;
        }
        // The shell expands short (8.3) names. Compare the parent directories
        // because uninstall has already moved the executable out of the way.
        let (Some(name), Some(dir)) = (path.file_name(), path.parent()) else {
            return false;
        };
        path.is_absolute()
            && name.eq_ignore_ascii_case(self.exe.file_name().unwrap())
            && fs::canonicalize(dir).is_ok_and(|actual| {
                fs::canonicalize(self.exe.parent().unwrap()).is_ok_and(|expected| {
                    actual
                        .as_os_str()
                        .eq_ignore_ascii_case(expected.as_os_str())
                })
            })
    }
    fn uninstall_cmd(&self) -> String {
        format!("\"{}\" --uninstall", self.exe.display())
    }
    fn owned(&self) -> Result<bool> {
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey(&self.key) {
            Ok(key) => {
                let cmd: String = key.get_value("UninstallString").map_err(err)?;
                if !cmd.eq_ignore_ascii_case(&self.uninstall_cmd()) {
                    return Err("已存在其他程序的卸载记录，已取消操作。".into());
                }
                Ok(true)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(err(e)),
        }
    }
    fn shortcut(&self, remove: bool) -> Result<()> {
        use windows::{
            core::{Interface, HSTRING},
            Win32::{
                System::Com::*,
                UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH},
            },
        };

        let exists = self.shortcut.try_exists().map_err(err)?;
        if remove && !exists {
            return Ok(());
        }
        // WScript.Shell may reject a target outside the Windows ANSI code page.
        // Use the wide shell interface for both the shortcut and its target.
        let path = HSTRING::from(self.shortcut.as_os_str());
        let app = HSTRING::from(self.exe.as_os_str());
        let owned = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|e| e.to_string())?;
            let result = (|| -> windows::core::Result<bool> {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let file: IPersistFile = link.cast()?;
                if exists {
                    file.Load(&path, STGM_READ)?;
                    let mut target = vec![0; 32768];
                    let mut arguments = vec![0; 32768];
                    link.GetPath(&mut target, null_mut(), SLGP_RAWPATH.0 as u32)?;
                    link.GetArguments(&mut arguments)?;
                    let len = target.iter().position(|&u| u == 0).unwrap_or(target.len());
                    return Ok(arguments[0] == 0
                        && String::from_utf16(&target[..len])
                            .is_ok_and(|p| self.is_target(Path::new(&p))));
                }
                link.SetPath(&app)?;
                link.SetWorkingDirectory(&HSTRING::from(self.exe.parent().unwrap().as_os_str()))?;
                link.SetDescription(windows::core::w!("NewPC"))?;
                file.Save(&path, true)?;
                Ok(true)
            })();
            // Release both interfaces on this worker before leaving the apartment.
            CoUninitialize();
            result.map_err(|e| format!("无法更新开始菜单快捷方式，{e}"))?
        };
        match (remove, owned) {
            (true, true) => fs::remove_file(&self.shortcut).map_err(err),
            (false, false) => Err("开始菜单已有其他同名快捷方式，已取消安装。".into()),
            _ => Ok(()),
        }
    }
    fn register(&self) -> Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(&self.key)
            .map_err(err)?;
        for (name, value) in [
            ("UninstallString", self.uninstall_cmd()),
            ("DisplayName", "NewPC".into()),
            ("Publisher", env!("NEWPC_COMPILED_PUBLISHER").into()),
            (
                "InstallLocation",
                self.exe.parent().unwrap().display().to_string(),
            ),
            ("DisplayIcon", format!("\"{}\",0", self.exe.display())),
            ("DisplayVersion", env!("CARGO_PKG_VERSION").into()),
            ("NewPCBuild", update::current()),
        ] {
            key.set_value(name, &value).map_err(err)?;
        }
        key.set_value("NoModify", &1u32).map_err(err)?;
        key.set_value("NoRepair", &1u32).map_err(err)
    }
    fn unregister(&self) -> Result<()> {
        RegKey::predef(HKEY_CURRENT_USER)
            .delete_subkey(&self.key)
            .map_err(err)
    }
    fn install(&self, bytes: &[u8], start: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        let owned = self.owned()?;
        if !owned && (self.exe.exists() || self.shortcut.exists()) {
            return Err("目标目录或开始菜单已有同名文件。请先检查文件，以免覆盖。".into());
        }
        let dir = self.exe.parent().unwrap();
        fs::create_dir_all(dir).map_err(err)?;
        let had_link = self.shortcut.exists();
        let result = replace(&self.exe, bytes, |path| {
            self.shortcut(false)?;
            let result = self.register().and_then(|_| start(path));
            if result.is_err() {
                if !had_link {
                    let _ = self.shortcut(true);
                }
                if !owned {
                    let _ = self.unregister();
                }
            }
            result
        });
        if result.is_err() {
            let _ = fs::remove_dir(dir);
        }
        result
    }
    fn uninstall(&self) -> Result<()> {
        if !self.owned()? {
            return Err("找不到 NewPC 的安装记录。".into());
        }
        let old = sibling(&self.exe, "old")?;
        fs::rename(&self.exe, &old).map_err(err)?;
        if let Err(e) = self.shortcut(true).and_then(|_| self.unregister()) {
            fs::rename(&old, &self.exe).map_err(err)?;
            let _ = self.shortcut(false);
            return Err(e);
        }
        discard(&old, true);
        Ok(())
    }
}

fn sibling(target: &Path, extension: &str) -> Result<PathBuf> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = target.with_file_name(format!(".newpc-{}-{nonce}.{extension}", process::id()));
    if path.try_exists().map_err(err)? {
        return Err("临时文件已存在，请重试。".into());
    }
    Ok(path)
}

// On Windows the running image may be renamed but cannot always be unlinked
// until exit. The helper is restricted to one generated filename, never a tree.
fn discard(old: &Path, uninstall: bool) {
    if fs::remove_file(old).is_ok() {
        if uninstall {
            let _ = fs::remove_dir(old.parent().unwrap());
        }
        return;
    }
    if let Ok(mut cmd) = powershell(
        r#"
        Wait-Process -Id ([int]$env:NEWPC_PARENT) -ErrorAction SilentlyContinue
        [IO.File]::Delete($env:NEWPC_OLD)
        if ($env:NEWPC_REMOVE_DIR -eq '1') {
            try { [IO.Directory]::Delete([IO.Path]::GetDirectoryName($env:NEWPC_OLD), $false) } catch {}
        }
    "#,
    ) {
        let _ = cmd
            // Avoid holding the install directory open during removal.
            .current_dir(env::temp_dir())
            .env("NEWPC_PARENT", process::id().to_string())
            .env("NEWPC_OLD", old)
            .env("NEWPC_REMOVE_DIR", if uninstall { "1" } else { "0" })
            .spawn();
    }
}

// Stage on the same volume. Keep the old image until the replacement starts.
fn replace(target: &Path, bytes: &[u8], start: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let staged = sibling(target, "tmp")?;
    let old = sibling(target, "old")?;
    let mut file = fs::File::create_new(&staged).map_err(err)?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = (|| {
        written.map_err(err)?;
        let existing = target.try_exists().map_err(err)?;
        if existing {
            fs::rename(target, &old).map_err(err)?;
        }
        let swapped = fs::rename(&staged, target).map_err(err);
        let started = swapped.and_then(|_| {
            start(target).inspect_err(|_| {
                let _ = fs::remove_file(target);
            })
        });
        if existing {
            if started.is_ok() {
                discard(&old, false);
            } else {
                fs::rename(&old, target)
                    .map_err(|e| format!("还原失败，原文件位于 {}，{e}", old.display()))?;
            }
        }
        started
    })();
    if result.is_err() {
        let _ = fs::remove_file(staged);
    }
    result
}

fn launch(path: &Path) -> Result<()> {
    Command::new(path)
        .current_dir(path.parent().unwrap())
        .spawn()
        .map_err(err)?;
    Ok(())
}

pub fn update(bytes: &[u8]) -> Result<()> {
    let path = env::current_exe().map_err(err)?;
    replace(&path, bytes, launch)
}

pub fn installed() -> bool {
    Layout::user().is_ok_and(|layout| layout.running() && layout.owned() == Ok(true))
}

pub fn sync_version() -> Result<()> {
    let layout = Layout::user()?;
    if layout.running() && layout.owned()? {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(&layout.key)
            .map_err(err)?;
        if key.get_value::<String, _>("NewPCBuild").ok() != Some(update::current()) {
            layout.register()?;
        }
    }
    Ok(())
}

pub fn prompt(remove: bool) -> Result<String> {
    let layout = Layout::user()?;
    if remove && !layout.running() {
        return Err("请从已安装的 NewPC 执行卸载。".into());
    }
    let effect = if remove {
        "移除 NewPC 程序、开始菜单快捷方式和卸载记录。\n保留已安装的开发环境、软件和个人设置。"
    } else if layout.owned()? {
        "将使用此版本覆盖当前用户已安装的 NewPC，然后重新启动。"
    } else {
        "仅为当前用户安装，添加开始菜单快捷方式和 Windows 卸载入口。安装后会打开新版窗口，原便携文件会保留。"
    };
    Ok(format!(
        "NewPC  {}\n{}\n\n{effect}",
        update::current(),
        layout.exe.display()
    ))
}

pub fn run(remove: bool) -> Result<()> {
    let layout = Layout::user()?;
    if remove {
        if !layout.running() {
            return Err("请从已安装的 NewPC 执行卸载。".into());
        }
        layout.uninstall()
    } else {
        if layout.running() {
            return Err("程序已位于安装目录。".into());
        }
        let bytes = fs::read(env::current_exe().map_err(err)?).map_err(err)?;
        layout.install(&bytes, launch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_user_install_repair_rollback_and_removal() {
        let name = format!("NewPC-test-{}", process::id());
        let dir = env::temp_dir().join(&name);
        fs::create_dir(&dir).unwrap();
        let layout = Layout {
            exe: dir.join(r"带 空格\NewPC.exe"),
            shortcut: dir.join("NewPC 快捷方式 Ω.lnk"),
            key: format!(r"Software\{name}"),
        };
        assert!(!layout.owned().unwrap());
        fs::write(&layout.shortcut, b"unrelated").unwrap();
        assert!(layout.install(b"v1", |_| Ok(())).is_err());
        assert_eq!(fs::read(&layout.shortcut).unwrap(), b"unrelated");
        fs::remove_file(&layout.shortcut).unwrap();
        assert!(layout
            .install(b"v1", |_| Err("launch failed".into()))
            .is_err());
        assert!(!layout.exe.exists() && !layout.shortcut.exists() && !layout.owned().unwrap());
        layout.install(b"v1", |_| Ok(())).unwrap();
        assert!(layout.owned().unwrap());
        assert!(layout.shortcut.is_file());
        let full = fs::canonicalize(&layout.exe).unwrap();
        assert!(layout.is_target(&full));
        assert!(!layout.is_target(&full.with_file_name("Other.exe")));
        assert!(!layout.is_target(&dir.join("NewPC.exe")));
        let reg = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(&layout.key)
            .unwrap();
        assert_eq!(
            reg.get_value::<String, _>("DisplayVersion").unwrap(),
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(
            reg.get_value::<String, _>("NewPCBuild").unwrap(),
            update::current()
        );
        assert_eq!(
            reg.get_value::<String, _>("UninstallString").unwrap(),
            layout.uninstall_cmd()
        );
        drop(reg);
        assert!(replace(&layout.exe, b"v2", |_| Err("launch failed".into())).is_err());
        assert_eq!(fs::read(&layout.exe).unwrap(), b"v1");
        layout.install(b"v2", |_| Ok(())).unwrap();
        assert_eq!(fs::read(&layout.exe).unwrap(), b"v2");
        let other = layout.exe.with_file_name("keep.txt");
        fs::write(&other, b"keep").unwrap();
        layout.uninstall().unwrap();
        assert!(!layout.exe.exists() && !layout.shortcut.exists() && !layout.owned().unwrap());
        assert_eq!(fs::read(&other).unwrap(), b"keep");
        fs::remove_file(other).unwrap();
        fs::remove_dir(layout.exe.parent().unwrap()).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[ignore = "requires private runner copy and loopback release in tests/silent.mjs"]
    fn live_update() {
        let path = env::current_exe().unwrap();
        assert_eq!(path.file_name().unwrap(), "NewPC-update-fixture.exe");
        let port = env::var("FIXTURE_PORT").unwrap().parse::<u16>().unwrap();
        let base = format!("http://127.0.0.1:{port}");
        let release = update::latest(&base).unwrap().unwrap();
        let bytes = update::download(&base, release);
        if env::var("FIXTURE_EXPECT").unwrap() == "corrupt" {
            assert!(bytes.unwrap_err().contains("SHA256"));
            return;
        }
        replace(&path, &bytes.unwrap(), |p| {
            let child = Command::new(p).arg("--version").output().map_err(err)?;
            assert!(child.status.success());
            assert!(String::from_utf8_lossy(&child.stdout).contains(&update::current()));
            Ok(())
        })
        .unwrap();
    }
}
