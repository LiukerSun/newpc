//! Switch JDKs without executing discovered binaries. Read persistent values on
//! every scan: a running launcher inherits a stale environment after MSI or UAC.
use crate::{dev, err, versions, wide, App, Result};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::{
        Environment::ExpandEnvironmentStringsW,
        Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
    },
    UI::{Shell::*, WindowsAndMessaging::*},
};
use winreg::{
    enums::*,
    types::{FromRegValue, ToRegValue},
    RegKey, RegValue,
};

pub const VENDORS: [&str; 6] = [
    "Microsoft",
    "Java",
    "Eclipse Adoptium",
    "Amazon Corretto",
    "Zulu",
    "BellSoft",
];
const SYSTEM: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

#[derive(Default, Clone)]
pub struct Jdks {
    pub homes: Vec<(String, PathBuf)>,
    pub current: Option<String>,
}

fn same(a: &Path, b: &Path) -> bool {
    a.components()
        .map(|c| c.as_os_str().to_ascii_lowercase())
        .eq(b.components().map(|c| c.as_os_str().to_ascii_lowercase()))
}

fn expanded(value: &str) -> PathBuf {
    let value = value.trim().trim_matches('"');
    if !value.contains('%') {
        return value.into();
    }
    let mut buf = vec![0; 32768];
    let n = unsafe {
        ExpandEnvironmentStringsW(wide(value).as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    if n == 0 || n > buf.len() {
        return PathBuf::new();
    }
    String::from_utf16_lossy(&buf[..n - 1]).into()
}

fn entries<'a>(path: &'a str, home: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
    path.split(';')
        .map(move |entry| {
            let value = Path::new(entry.trim().trim_matches('"'));
            if same(value, Path::new(r"%JAVA_HOME%\bin")) {
                home.join("bin")
            } else {
                expanded(entry)
            }
        })
        .filter(|dir| dir.is_absolute())
}

fn first_java(path: &str, home: &Path) -> Option<PathBuf> {
    entries(path, home)
        .find(|bin| bin.join("java.exe").is_file() || bin.join("javac.exe").is_file())
}

// Move only the requested bin to the front. Do not expand, normalize or
// reorder other entries (including %SystemRoot% and non-JDK PATH shims).
fn prepend(raw: &str, bin: &Path) -> Result<String> {
    let mut out = bin.to_str().ok_or("JDK 路径编码无效")?.to_owned();
    if out.contains([';', '%', '"']) {
        return Err("JDK 路径含有不支持的字符".into());
    }
    if !raw.is_empty() {
        for entry in raw.split(';') {
            let p = Path::new(entry.trim().trim_matches('"'));
            if !same(p, bin) && !same(p, Path::new(r"%JAVA_HOME%\bin")) {
                out.push(';');
                out.push_str(entry);
            }
        }
    }
    if out.encode_utf16().count() >= 32767 {
        return Err("Path 太长，已取消切换".into());
    }
    Ok(out)
}

fn key(machine: bool, write: bool) -> io::Result<RegKey> {
    let (hive, name) = if machine {
        (HKEY_LOCAL_MACHINE, SYSTEM)
    } else {
        (HKEY_CURRENT_USER, "Environment")
    };
    RegKey::predef(hive)
        .open_subkey_with_flags(name, KEY_READ | if write { KEY_SET_VALUE } else { 0 })
}

fn read(key: &RegKey, name: &str) -> Result<Option<RegValue>> {
    match key.get_raw_value(name) {
        Ok(value) if matches!(value.vtype, REG_SZ | REG_EXPAND_SZ) => Ok(Some(value)),
        Ok(_) => Err(format!("{name} 注册表类型不受支持")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}

fn string(value: &Option<RegValue>) -> Result<String> {
    Ok(value
        .as_ref()
        .map(String::from_reg_value)
        .transpose()
        .map_err(err)?
        .unwrap_or_default())
}

fn restore(key: &RegKey, name: &str, value: &Option<RegValue>) -> io::Result<()> {
    match value {
        Some(old) => key.set_raw_value(name, old),
        None => key.delete_value(name),
    }
}

struct Settings {
    machine: bool,
    home: PathBuf,
    bin: Option<PathBuf>,
}

fn settings() -> Result<Settings> {
    let system = key(true, false).map_err(err)?;
    let user = key(false, false).map_err(err)?;
    let system_home = expanded(&string(&read(&system, "JAVA_HOME")?)?);
    let home = if let Some(v) = read(&user, "JAVA_HOME")? {
        expanded(&String::from_reg_value(&v).map_err(err)?)
    } else {
        system_home.clone()
    };
    let system_path = string(&read(&system, "Path")?)?;
    let user_path = string(&read(&user, "Path")?)?;
    let system_bin = first_java(&system_path, &system_home);
    let machine = system_bin.is_some()
        || system_path.split(';').any(|v| {
            same(
                Path::new(v.trim().trim_matches('"')),
                Path::new(r"%JAVA_HOME%\bin"),
            )
        });
    let bin = system_bin.or_else(|| first_java(&user_path, &home));
    Ok(Settings { machine, home, bin })
}

impl Jdks {
    pub fn home(&self, v: &str) -> Option<&Path> {
        self.homes
            .iter()
            .find(|(version, _)| version == v)
            .map(|(_, home)| home.as_path())
    }
    pub fn refresh(&mut self) {
        self.current = None;
        if self.homes.is_empty() {
            return;
        }
        if let Ok(s) = settings() {
            self.homes.sort_by_key(|(_, p)| !same(p, &s.home));
            if s.bin.is_some_and(|bin| same(&bin, &s.home.join("bin"))) {
                self.current = self
                    .homes
                    .iter()
                    .find(|(_, p)| same(p, &s.home))
                    .map(|(v, _)| v.clone());
            }
        }
    }
    pub fn prompt(&self, v: &str) -> Result<String> {
        let home = self.home(v).ok_or("未找到目标 JDK")?;
        let scope = if settings()?.machine {
            "系统 Path 中已有 Java。将更新系统环境变量，影响所有用户，可能需要管理员授权。"
        } else {
            "仅更新当前用户的环境变量。"
        };
        Ok(format!("JDK  {}   →   {v}\n{}\n\n{scope}\n将设置 JAVA_HOME，并将该 JDK 的 bin 放在 Path 首位。请在切换后重新打开终端或 IDE。",self.current.as_deref().unwrap_or("未确认"),home.display()))
    }
}

fn write(key: &RegKey, home: &Path, change_path: bool) -> Result<()> {
    let old_home = read(key, "JAVA_HOME")?;
    let new_path = if change_path {
        let path = read(key, "Path")?;
        let mut v = prepend(&string(&path)?, &home.join("bin"))?.to_reg_value();
        v.vtype = path.map_or(REG_EXPAND_SZ, |old| old.vtype);
        Some(v)
    } else {
        None
    };
    key.set_value("JAVA_HOME", &home.as_os_str()).map_err(err)?;
    if let Some(path) = new_path {
        if let Err(e) = key.set_raw_value("Path", &path) {
            restore(key, "JAVA_HOME", &old_home)
                .map_err(|r| format!("{e}，还原 JAVA_HOME 失败，{r}"))?;
            return Err(err(e));
        }
    }
    Ok(())
}

fn notify() {
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide("Environment").as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            500,
            null_mut(),
        );
    }
}

fn token(home: &Path, v: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(format!("{v}|{}", home.display()).to_ascii_lowercase())
    )
}

// Never elevate a caller-supplied path. Resolve the selection again under the
// system's actual Program Files and reject junctions to user-writable trees.
fn protected(id: &str) -> Result<PathBuf> {
    let mut root = [0; 260];
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            CSIDL_PROGRAM_FILES as i32,
            null_mut(),
            0,
            root.as_mut_ptr(),
        )
    } != 0
    {
        return Err("无法定位 Program Files".into());
    }
    let root = PathBuf::from(String::from_utf16_lossy(
        &root[..root.iter().position(|c| *c == 0).unwrap_or(root.len())],
    ));
    let normal = |path: &Path| {
        fs::canonicalize(path).is_ok_and(|p| {
            p.to_string_lossy()
                .strip_prefix(r"\\?\")
                .is_some_and(|s| same(Path::new(s), path))
        })
    };
    for vendor in VENDORS {
        for home in dev::children(&root.join(vendor)) {
            let bin = home.join("bin");
            if !normal(&bin) || !normal(&bin.join("java.exe")) || !normal(&bin.join("javac.exe")) {
                continue;
            }
            if dev::installed_jdk(&bin).is_some_and(|(v, _)| token(&home, &v) == id) {
                return Ok(home);
            }
        }
    }
    Err("系统 Path 中已有 Java。为保护其他用户，系统默认 JDK 需安装在 Program Files 下受支持的厂商目录中。".into())
}

pub fn elevated(id: &str) -> Result<()> {
    let home = protected(id)?;
    write(&key(true, true).map_err(err)?, &home, true)
}

fn system_switch(home: &Path, v: &str) -> Result<()> {
    let id = token(home, v);
    let verified = protected(&id)?;
    match key(true, true) {
        Ok(key) => return write(&key, &verified, true),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => (),
        Err(e) => return Err(err(e)),
    }
    let exe = wide(
        env::current_exe()
            .map_err(err)?
            .to_str()
            .ok_or("无法定位 NewPC")?,
    );
    let verb = wide("runas");
    let args = wide(&format!("--set-java-machine {id}"));
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpFile: exe.as_ptr(),
            lpVerb: verb.as_ptr(),
            lpParameters: args.as_ptr(),
            nShow: SW_HIDE,
            ..std::mem::zeroed()
        };
        if ShellExecuteExW(&mut info) == 0 {
            return Err(format!("未取得管理员授权，{}", io::Error::last_os_error()));
        }
        let mut code = 1;
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0
            && code == 0;
        CloseHandle(info.hProcess);
        if !ok {
            return Err("无法更新系统环境变量，请检查权限或重新检测 JDK。".into());
        }
    }
    Ok(())
}

fn apply(home: &Path, v: &str) -> Result<()> {
    let bin = home.join("bin");
    if !home.is_absolute()
        || !bin.join("java.exe").is_file()
        || !dev::installed_jdk(&bin).is_some_and(|(found, _)| found == v)
    {
        return Err("JDK 目录已变化，请重新检测。".into());
    }
    let machine = settings()?.machine;
    let user = key(false, true).map_err(err)?;
    if machine {
        let old = read(&user, "JAVA_HOME")?;
        // UAC may use another account. The unelevated parent owns HKCU.
        if old.is_some() {
            write(&user, home, false)?;
        }
        if let Err(e) = system_switch(home, v) {
            if old.is_some() {
                restore(&user, "JAVA_HOME", &old)
                    .map_err(|r| format!("{e}，还原用户 JAVA_HOME 失败，{r}"))?;
            }
            return Err(e);
        }
    } else {
        write(&user, home, true)?;
    }
    notify();
    Ok(())
}

pub fn switch(app: &mut App, v: &str) -> Result<String> {
    let tool = app.tool.filter(|t| t.key == "java").ok_or("仅支持 Java")?;
    let home = app.jdks.home(v).ok_or("未找到完整的本地 JDK")?.to_owned();
    let result = apply(&home, v);
    if result.is_ok() {
        versions::apply(app, None)?;
    }
    dev::detect(app, tool);
    result?;
    if app.active() != Some(v) {
        return Err("已写入环境变量，但复检未确认 JAVA_HOME 与 Path 一致。请重新检测。".into());
    }
    Ok(format!("默认 JDK 已切换到 {v}，请重新打开终端或 IDE。"))
}

pub fn select(requested: &str) -> Result<String> {
    let mut app = dev::pick("java").unwrap().remove(0);
    let tool = app.tool.unwrap();
    dev::detect(&mut app, tool);
    let v = app
        .installed_version(requested)
        .or_else(|| {
            app.versions
                .iter()
                .find(|v| v.split('.').next() == Some(requested) && app.can_switch(v))
                .map(String::as_str)
        })
        .ok_or("未找到该版本的 JDK")?
        .to_owned();
    switch(&mut app, &v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_path_and_avoid_duplicates() {
        let bin = Path::new(r"C:\Java\21\bin");
        let old =
            r#"%SystemRoot%\System32;C:\Java\17\bin;"c:\JAVA\21\bin\";%JAVA_HOME%\bin;D:\Other;;"#;
        let changed = prepend(old, bin).unwrap();
        assert_eq!(
            changed,
            r"C:\Java\21\bin;%SystemRoot%\System32;C:\Java\17\bin;D:\Other;;"
        );
        assert_eq!(prepend(&changed, bin).unwrap(), changed);
        assert_eq!(prepend("", bin).unwrap(), bin.to_string_lossy());
        assert!(prepend("", Path::new(r"C:\alt;dir")).is_err());
    }
}
