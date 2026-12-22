use crate::{err, App, Result};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

fn invalid(c: char) -> bool {
    c.is_control() || r#"<>:"/\|?*"#.contains(c)
}
fn reserved(s: &str) -> bool {
    let base = s.split('.').next().unwrap_or("").trim_end().to_uppercase();
    matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        base.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}
fn folder(name: &str) -> String {
    let clean = name.trim().replace(invalid, "_");
    let clean = clean.trim_end_matches([' ', '.']);
    if clean.is_empty() {
        "App".into()
    } else if reserved(clean) {
        format!("_{clean}")
    } else {
        clean.into()
    }
}

pub(crate) struct Layout {
    pub root: Option<PathBuf>,
    pub allow_default: bool,
    paths: HashMap<String, PathBuf>,
}
impl Layout {
    pub fn new(text: &str, allow_default: bool, apps: &[App]) -> Result<Self> {
        let mut paths = HashMap::new();
        let text = text.trim().replace('/', "\\");
        if text.is_empty() {
            return Ok(Self {
                root: None,
                allow_default: false,
                paths,
            });
        }
        if text.len() < 3
            || !text.as_bytes()[0].is_ascii_alphabetic()
            || !text[1..].starts_with(":\\")
            || text[3..]
                .split('\\')
                .any(|v| v.ends_with(['.', ' ']) || reserved(v) || v.contains(invalid))
        {
            return Err(r"请输入有效的本地绝对路径，例如 D:\Apps".into());
        }
        let root = PathBuf::from(text);
        let mut used = HashSet::new();
        for p in apps {
            let base = folder(&p.name);
            let mut name = base.clone();
            for n in 2.. {
                if used.insert(name.to_uppercase()) {
                    break;
                }
                name = format!("{base} ({n})");
            }
            paths.insert(p.id.clone(), root.join(name));
        }
        Ok(Self {
            root: Some(root),
            allow_default,
            paths,
        })
    }
    pub fn target(&self, p: &App) -> Option<&Path> {
        self.paths.get(&p.id).map(PathBuf::as_path)
    }
    pub fn destination(&self, p: &App) -> Result<Option<&Path>> {
        if self.root.is_some() && p.file.ends_with(".msix") {
            if !self.allow_default {
                return Err("跳过（MSIX 由 Windows 管理安装目录）".into());
            }
            return Ok(None);
        }
        if self.root.is_some() && p.id.eq_ignore_ascii_case("Google.Chrome") {
            if !self.allow_default {
                return Err("跳过（Chrome 不支持指定目录）".into());
            }
            return Ok(None);
        }
        Ok(self.target(p))
    }
    pub fn preview(&self, p: &App) -> String {
        match self.destination(p) {
            Ok(None) => "厂商默认目录".into(),
            Err(reason) => reason,
            Ok(Some(path)) => path.display().to_string(),
        }
    }
}
pub fn prepare(path: &Path) -> Result<()> {
    if path.to_string_lossy().encode_utf16().count() >= 260 {
        return Err("目标路径过长，请缩短根目录或软件名称".into());
    }
    fs::create_dir_all(path.parent().ok_or("无效安装目录")?).map_err(err)?;
    match fs::symlink_metadata(path) {
        Ok(m) if !m.is_dir() || m.file_attributes() & 0x400 != 0 => {
            Err("安装目录被文件或重解析点占用".into())
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(err(e)),
        _ => Ok(()),
    }
}
fn settings() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(|v| PathBuf::from(v).join(r"NewPC\install-root.txt"))
}
pub fn saved() -> String {
    settings()
        .and_then(|f| fs::read_to_string(f).ok())
        .unwrap_or_default()
}
pub fn remember(text: &str) -> Result<()> {
    let path = settings().ok_or("无法保存安装根目录")?;
    if text.is_empty() && !path.exists() {
        return Ok(());
    }
    fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    fs::write(path, text).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chrome_choice() {
        let apps = crate::catalog::parse(br#"[{"id":"Google.Chrome","name":"Chrome"}]"#).unwrap();
        for allow in [true, false] {
            let layout = Layout::new(r"D:\Apps", allow, &apps).unwrap();
            assert_eq!(layout.preview(&apps[0]).contains("默认"), allow);
            assert_eq!(layout.destination(&apps[0]).is_ok(), allow);
        }
    }
    #[test]
    fn safe_child_paths() {
        let mut list = crate::catalog("").unwrap();
        for (p, name) in list.iter_mut().zip([
            "Git",
            "GIT",
            "..",
            "NUL.txt",
            "中文 / 工具",
            "C:\\test",
            "Git (2)",
        ]) {
            p.name = name.into()
        }
        let layout = Layout::new(r"D:\My Apps", false, &list).unwrap();
        let mut used = HashSet::new();
        for app in &list {
            let path = layout.target(app).unwrap();
            assert_eq!(path.parent(), Some(Path::new(r"D:\My Apps")));
            assert!(used.insert(path.to_string_lossy().to_uppercase()));
        }
        assert_eq!(folder("NUL.txt"), "_NUL.txt");
        assert_eq!(folder("a/b."), "a_b");
        for bad in [
            "relative",
            r"C:folder",
            r"C:\..\tools",
            r"\\host\share",
            r"D:\CON",
            r#"C:\bad"dir"#,
        ] {
            assert!(Layout::new(bad, false, &list).is_err())
        }
    }
}
