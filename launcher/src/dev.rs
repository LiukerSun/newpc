//! Local, opt-in development presets. Detection never executes discovered binaries.
use crate::{versions, App};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub struct Tool {
    pub key: &'static str,
    pub id: &'static str,
    name: &'static str,
    pub detail: &'static str,
    url: &'static str,
}

pub(crate) const TOOLS: &[Tool] = &[
    Tool {
        key: "go",
        id: "GoLang.Go",
        name: "Go",
        detail: "Go SDK  ·  gofmt",
        url: "https://go.dev/dl/",
    },
    Tool {
        key: "rust",
        id: "Rustlang.Rustup",
        name: "Rust",
        detail: "Stable GNU  ·  rustup  ·  Cargo",
        url: "https://rustup.rs/",
    },
    Tool {
        key: "python",
        id: "Python.Python.3.14",
        name: "Python",
        detail: "Python 3.14  ·  pip",
        url: "https://www.python.org/downloads/windows/",
    },
    Tool {
        key: "node",
        id: "OpenJS.NodeJS.LTS",
        name: "Node.js",
        detail: "LTS  ·  npm  ·  npx",
        url: "https://nodejs.org/en/download",
    },
    Tool {
        key: "java",
        id: "Microsoft.OpenJDK.21",
        name: "Java",
        detail: "Microsoft OpenJDK 21  ·  javac",
        url: "https://learn.microsoft.com/java/openjdk/download",
    },
    Tool {
        key: "dotnet",
        id: "Microsoft.DotNet.SDK.10",
        name: ".NET",
        detail: ".NET SDK 10  ·  dotnet CLI",
        url: "https://dotnet.microsoft.com/download/dotnet/10.0",
    },
];

pub fn catalog() -> Vec<App> {
    TOOLS
        .iter()
        .map(|tool| App {
            tool: Some(tool),
            id: tool.id.into(),
            name: tool.name.into(),
            url: tool.url.into(),
            ..App::default()
        })
        .collect()
}

impl Tool {
    pub fn detail(&self, p: &App) -> &'static str {
        if p.target.is_none() {
            return self.detail;
        }
        match self.key {
            "go" => self.detail,
            "rust" => "GNU  ·  rustup  ·  Cargo",
            "python" => "CPython  ·  pip",
            "node" => "Node.js  ·  npm  ·  npx",
            "java" => "Microsoft OpenJDK  ·  javac",
            _ => ".NET SDK  ·  dotnet CLI",
        }
    }
}

pub fn pick(keys: &str) -> Option<Vec<App>> {
    let mut apps = catalog();
    if keys.eq_ignore_ascii_case("all") {
        for app in &mut apps {
            app.selected = true;
        }
    } else {
        for item in keys.split(',').map(str::trim) {
            let (key, target) = item
                .split_once('@')
                .map_or((item, None), |(k, v)| (k, Some(v)));
            let app = apps
                .iter_mut()
                .find(|p| p.tool.unwrap().key.eq_ignore_ascii_case(key))?;
            if app.selected && app.target.as_deref() != target {
                return None;
            }
            versions::apply(app, target).ok()?;
            app.selected = true;
        }
        apps.retain(|p| p.selected);
    }
    Some(apps)
}

pub fn rustup() -> Option<PathBuf> {
    folder("CARGO_HOME")
        .or_else(|| folder("USERPROFILE").map(|p| p.join(".cargo")))
        .map(|p| p.join(r"bin\rustup.exe"))
        .filter(|p| p.is_file())
}

pub(crate) fn folder(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub(crate) fn children(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}

// Read the string resource. The numeric PE build field in CPython encodes
// release flags as well as the patch number.
fn product_version(file: &Path) -> Option<String> {
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    use windows_sys::Win32::Storage::FileSystem::*;
    let path: Vec<_> = file.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 || size > 4 * 1024 * 1024 {
            return None;
        }
        let mut buffer = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, buffer.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let query = |key: &str| {
            let mut ptr = null_mut();
            let mut len = 0;
            if VerQueryValueW(
                buffer.as_ptr().cast(),
                crate::wide(key).as_ptr(),
                &mut ptr,
                &mut len,
            ) == 0
                || ptr.is_null()
            {
                return None;
            }
            Some((ptr.cast::<u16>(), len as usize))
        };
        let (lang, len) = query(r"\VarFileInfo\Translation")?;
        if len < 4 {
            return None;
        }
        let key = format!(
            r"\StringFileInfo\{:04x}{:04x}\ProductVersion",
            lang.read_unaligned(),
            lang.add(1).read_unaligned()
        );
        let (value, len) = query(&key)?;
        if !(1..=64).contains(&len) {
            return None;
        }
        let units: Vec<_> = (0..len)
            .map(|i| value.add(i).read_unaligned())
            .take_while(|c| *c != 0)
            .collect();
        let version = String::from_utf16(&units).ok()?;
        versions::numeric(&version).then_some(version)
    }
}

fn rust_version(root: &Path) -> Option<String> {
    let manifest = root.join(r"lib\rustlib\multirust-channel-manifest.toml");
    let version = fs::read_to_string(manifest).ok().and_then(|data| {
        data.split_once("[pkg.rustc]")?
            .1
            .trim_start()
            .lines()
            .next()?
            .strip_prefix("version = \"")?
            .split([' ', '"'])
            .next()
            .map(String::from)
    });
    version.or_else(|| Some(root.file_name()?.to_str()?.split('-').next()?.into()))
}

fn java_version(release: &str) -> Option<String> {
    let field = |key: &str| {
        release
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .map(|v| v.trim_matches('"'))
    };
    let v = field("JAVA_VERSION=")?;
    let normalized = match v.split('.').count() {
        1 => format!("{v}.0.0"),
        2 => format!("{v}.0"),
        _ => v.into(),
    };
    if let Some((base, build)) = field("JAVA_RUNTIME_VERSION=").and_then(|s| s.split_once('+')) {
        let n = build.split('-').next()?;
        if v == base && !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) {
            return Some(format!("{normalized}.{n}"));
        }
    }
    Some(normalized)
}

// Empty version means the files are complete but the exact version is unknown.
// An unknown version can never satisfy a pinned request.
pub(crate) fn inspect(key: &str, dir: &Path, found: &mut Vec<String>) {
    let has = |file: &str| dir.join(file).is_file();
    let version = match key {
        "go" if has("go.exe") && has("gofmt.exe") => dir.parent().and_then(|root| {
            let contents = fs::read_to_string(root.join("VERSION")).ok()?;
            Some(contents.lines().next()?.strip_prefix("go")?.into())
        }),
        "rust" if has("rustc.exe") && has("cargo.exe") && !has("rustup.exe") => {
            dir.parent().and_then(rust_version)
        }
        "node" if has("node.exe") && has("npm.cmd") => product_version(&dir.join("node.exe"))
            .or_else(|| Some(dir.file_name()?.to_str()?.strip_prefix('v')?.into())),
        "python"
            if has("python.exe")
                && (has(r"Scripts\pip.exe") || has(r"Lib\site-packages\pip\__init__.py")) =>
        {
            let Some(dll) = (8..=16)
                .map(|minor| format!("python3{minor}.dll"))
                .find(|dll| has(dll))
            else {
                return;
            };
            let v = product_version(&dir.join("python.exe"))
                .or_else(|| product_version(&dir.join(&dll)))
                .or_else(|| {
                    let name = dir.file_name()?.to_str()?;
                    (versions::numeric(name)
                        && name.split('.').count() == 3
                        && format!("python{}.dll", name.rsplit_once('.')?.0.replace('.', ""))
                            == dll)
                        .then(|| name.to_owned())
                });
            if v.is_none() && dll != "python314.dll" {
                return;
            }
            v
        }
        "java" if has("javac.exe") => {
            let Some(release) = dir
                .parent()
                .and_then(|p| fs::read_to_string(p.join("release")).ok())
            else {
                return;
            };
            let Some(v) = java_version(&release) else {
                return;
            };
            Some(v)
        }
        "dotnet" if has("dotnet.exe") => {
            for sdk in children(&dir.join("sdk")) {
                if let Some(v) = sdk
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|v| versions::numeric(v))
                {
                    if sdk.join("dotnet.dll").is_file() {
                        found.push(v.into());
                    }
                }
            }
            return;
        }
        _ => return,
    };
    found.push(version.filter(|v| versions::numeric(v)).unwrap_or_default());
}

#[cfg(test)]
fn complete(key: &str, dir: &Path) -> bool {
    let mut found = vec![];
    inspect(key, dir, &mut found);
    !found.is_empty()
}

fn default_match(key: &str, v: &str) -> bool {
    match key {
        "python" => v.is_empty() || v.starts_with("3.14."),
        "java" => v.starts_with("21."),
        "dotnet" => v.starts_with("10."),
        _ => true,
    }
}

pub fn detect(p: &mut App, tool: &Tool) {
    let key = tool.key;
    p.manager = crate::managers::find(key);
    let mut dirs = Vec::new();
    let programs = folder("ProgramFiles");
    let local = folder("LOCALAPPDATA");
    let home = folder("USERPROFILE");
    match key {
        "go" => {
            dirs.extend(programs.map(|p| p.join(r"Go\bin")));
            dirs.extend(folder("GOROOT").map(|p| p.join("bin")));
        }
        "rust" => {
            if let Some(root) = folder("RUSTUP_HOME")
                .or_else(|| home.as_ref().map(|p| p.join(".rustup")))
                .filter(|_| p.manager.is_none())
            {
                dirs.extend(children(&root.join("toolchains")).map(|p| p.join("bin")));
            }
            dirs.extend(
                folder("CARGO_HOME")
                    .or_else(|| home.map(|p| p.join(".cargo")))
                    .map(|p| p.join("bin")),
            );
        }
        "python" => {
            if let Some(local) = local {
                dirs.extend(children(&local.join(r"Programs\Python")));
            }
            if let Some(root) = programs {
                dirs.extend((8..=16).map(|m| root.join(format!("Python3{m}"))));
            }
        }
        "node" => {
            dirs.extend(programs.map(|p| p.join("nodejs")));
            dirs.extend(folder("NVM_SYMLINK"));
        }
        "java" => {
            dirs.extend(folder("JAVA_HOME").map(|p| p.join("bin")));
            if let Some(programs) = programs {
                for vendor in ["Microsoft", "Java", "Eclipse Adoptium"] {
                    dirs.extend(children(&programs.join(vendor)).map(|p| p.join("bin")));
                }
            }
        }
        "dotnet" => {
            dirs.extend(programs.map(|p| p.join("dotnet")));
            dirs.extend(folder("DOTNET_ROOT"));
            dirs.extend(home.map(|p| p.join(".dotnet")));
        }
        _ => return,
    }
    dirs.extend(
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).filter(|d| d.is_absolute()),
    );
    dirs.sort();
    dirs.dedup();
    p.versions.clear();
    if let Some(m) = &mut p.manager {
        m.inventory(key, &mut p.versions);
    }
    for dir in &dirs {
        inspect(key, dir, &mut p.versions);
    }
    versions::sort(&mut p.versions);
    let matched = if let Some(t) = p.target.as_ref() {
        p.versions.iter().find(|v| *v == t)
    } else {
        p.versions
            .iter()
            .find(|v| Some(v.as_str()) == p.active())
            .or_else(|| {
                p.versions.iter().find(|v| {
                    default_match(key, v) || p.manager.as_ref().is_some_and(|m| m.manages(v))
                })
            })
    };
    p.installed = matched.map(|v| {
        if v.is_empty() {
            "已检测到".into()
        } else {
            format!("已安装 {v}")
        }
    });
    let unknown = p.versions.iter().any(String::is_empty);
    p.versions.retain(|v| !v.is_empty());
    p.missing_hint = if p.installed.is_some() {
        None
    } else if let Some(v) = p.local_version() {
        Some(format!("本机 {v}"))
    } else if unknown {
        Some("版本未知".into())
    } else {
        match key {
            "python"
                if dirs.iter().any(|d| {
                    d.join("python314.dll").is_file()
                        && d.join("python.exe").is_file()
                        && !d.join(r"Scripts\pip.exe").is_file()
                        && !d.join(r"Lib\site-packages\pip\__init__.py").is_file()
                }) =>
            {
                Some("缺少 pip".into())
            }
            "dotnet" if dirs.iter().any(|d| d.join("dotnet.exe").is_file()) => {
                Some("缺少 SDK".into())
            }
            "rust" if dirs.iter().any(|d| d.join("rustup.exe").is_file()) => {
                Some("缺少工具链".into())
            }
            _ => None,
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_opt_in_and_isolated() {
        assert!(catalog().iter().all(|p| !p.selected && p.file.is_empty()));
        let picked = pick("rust,Go,go").unwrap();
        assert_eq!(
            picked.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["GoLang.Go", "Rustlang.Rustup"]
        );
        assert!(picked.iter().all(|p| p.selected));
        assert_eq!(pick("all").unwrap().len(), 6);
        for bad in ["", "go,", "all,go", "go,unknown", "--override"] {
            assert!(pick(bad).is_none());
        }
        let app =
            crate::catalog::parse(br#"[{"id":"Rustlang.Rustup","name":"Rust","tool":"rust","target":"1.95.0","versions":["1.95.0"]}]"#)
                .unwrap()
                .remove(0);
        assert!(app.tool.is_none());
        assert!(app.target.is_none() && app.versions.is_empty());
        assert!(!crate::winget::command(&app)
            .unwrap()
            .get_args()
            .any(|s| s == "--override"));
    }

    #[test]
    fn java_build_numbers_match_packages() {
        assert_eq!(
            java_version("JAVA_VERSION=\"21.0.9\"\nJAVA_RUNTIME_VERSION=\"21.0.9+10-LTS\"")
                .unwrap(),
            "21.0.9.10"
        );
        assert_eq!(
            java_version("JAVA_VERSION=\"17\"\nJAVA_RUNTIME_VERSION=\"17+35-LTS\"").unwrap(),
            "17.0.0.35"
        );
    }

    #[test]
    fn runtime_alias_and_empty_rustup_are_not_sdks() {
        let dir = env::temp_dir().join(format!("newpc-scan-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for file in [
            "python.exe",
            "python314.dll",
            "dotnet.exe",
            "rustup.exe",
            "rustc.exe",
            "cargo.exe",
            "java.exe",
            "node.exe",
        ] {
            fs::write(dir.join(file), []).unwrap();
        }
        for t in TOOLS {
            assert!(!complete(t.key, &dir), "{}", t.key);
        }
        fs::create_dir_all(dir.join(r"sdk\10.0.100")).unwrap();
        fs::create_dir(dir.join("Scripts")).unwrap();
        fs::create_dir(dir.join("bin")).unwrap();
        for file in [
            r"sdk\10.0.100\dotnet.dll",
            r"Scripts\pip.exe",
            "npm.cmd",
            r"bin\javac.exe",
            "go.exe",
            "gofmt.exe",
        ] {
            fs::write(dir.join(file), []).unwrap();
        }
        fs::write(dir.join("release"), "JAVA_VERSION=\"21.0.1\"").unwrap();
        fs::remove_file(dir.join("rustup.exe")).unwrap();
        for key in ["go", "dotnet", "python", "rust", "node"] {
            assert!(complete(key, &dir), "{key}");
        }
        assert!(complete("java", &dir.join("bin")));
        fs::remove_dir_all(dir).unwrap();
    }
}
