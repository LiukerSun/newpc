use super::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::*;

pub(crate) fn value(key: HKEY, sub: &[u16], name: &str) -> String {
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let code = unsafe {
        RegGetValueW(
            key,
            sub.as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if code != 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)])
        .trim()
        .to_string()
}
fn registry() -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let path = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let mut key = null_mut();
            if unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, KEY_READ | view, &mut key) } != 0 {
                continue;
            }
            for i in 0.. {
                let mut buf = [0u16; 256];
                let mut len = buf.len() as u32;
                if unsafe {
                    RegEnumKeyExW(
                        key,
                        i,
                        buf.as_mut_ptr(),
                        &mut len,
                        null(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                    )
                } != 0
                {
                    break;
                }
                let name = value(key, &buf, "DisplayName");
                if !name.is_empty() {
                    entries.push((name.to_lowercase(), value(key, &buf, "DisplayVersion")))
                }
            }
            unsafe {
                RegCloseKey(key);
            }
        }
    }
    entries
}
fn matches(p: &App, name: &str) -> bool {
    match p.id.to_ascii_lowercase().as_str() {
        "clashvergerev.clashvergerev" => matches!(
            name,
            "clash verge" | "clash verge rev" | "clash verge rev (current user)"
        ),
        "google.chrome" => name == "google chrome",
        "git.git" => {
            matches!(name, "git" | "git for windows")
                || name
                    .strip_prefix("git version ")
                    .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        }
        "microsoft.visualstudiocode" => matches!(
            name,
            "microsoft visual studio code"
                | "microsoft visual studio code (user)"
                | "visual studio code"
                | "visual studio code (user)"
        ),
        "7zip.7zip" => {
            name == "7-zip"
                || name.strip_prefix("7-zip ").is_some_and(|v| {
                    v.starts_with(|c: char| c.is_ascii_digit()) && !v.contains("sdk")
                })
        }
        "github.cli" => matches!(name, "github cli" | "github cli (x64)"),
        "openai.codex" => matches!(name, "codex cli" | "openai codex cli"),
        _ => name == p.name.trim().to_lowercase() || name == p.id.to_lowercase(),
    }
}
fn file_found(id: &str) -> bool {
    let (rel, commands): (&[&str], &[&str]) = match id.to_ascii_lowercase().as_str() {
        "clashvergerev.clashvergerev" => (
            &[
                r"Clash Verge\clash-verge.exe",
                r"Clash Verge Rev\clash-verge.exe",
            ],
            &["clash-verge.exe"],
        ),
        "google.chrome" => (&[r"Google\Chrome\Application\chrome.exe"], &[]),
        "git.git" => (&[r"Git\cmd\git.exe"], &["git.exe"]),
        "microsoft.visualstudiocode" => (&[r"Microsoft VS Code\Code.exe"], &["code.cmd"]),
        "7zip.7zip" => (&[r"7-Zip\7z.exe"], &["7z.exe"]),
        "github.cli" => (&[r"GitHub CLI\gh.exe"], &["gh.exe"]),
        "openai.codex" => (&[], &["codex.exe", "codex.cmd", "codex.ps1"]),
        _ => return false,
    };
    let mut dirs = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(path) = env::var_os(key) {
            let d = PathBuf::from(path);
            dirs.push(d.join("Programs"));
            dirs.push(d);
        }
    }
    if dirs.iter().any(|d| rel.iter().any(|r| d.join(r).is_file())) {
        return true;
    }
    if id.eq_ignore_ascii_case("GitHub.cli")
        && env::var_os("USERPROFILE")
            .is_some_and(|d| PathBuf::from(d).join(r"gh-portable\bin\gh.exe").is_file())
    {
        return true;
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|d| d.is_absolute())
        .any(|d| commands.iter().any(|exe| d.join(exe).is_file()))
}
pub fn scan(apps: &mut [App]) {
    let mut entries = None;
    for p in apps {
        if let Some(tool) = p.tool {
            dev::detect(p, tool);
            continue;
        }
        if p.id.eq_ignore_ascii_case("OpenAI.ChatGPT") && p.file.ends_with(".msix") {
            p.installed = install::powershell(
                "(Get-AppxPackage -Name OpenAI.Codex -ErrorAction Stop).Version",
            )
            .and_then(|mut cmd| cmd.output().map_err(err))
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .filter(|v| !v.is_empty())
            .map(|v| format!("已安装 {v}"));
            continue;
        }
        p.installed = entries
            .get_or_insert_with(registry)
            .iter()
            .find(|(name, _)| matches(p, name))
            .map(|(_, v)| format!("已安装 {v}").trim_end().to_string())
            .or_else(|| file_found(&p.id).then(|| "已检测到程序文件".to_string()));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_product() {
        let list = catalog("").unwrap();
        for (id, yes, no) in [
            ("Git.Git", "git", "github cli"),
            ("Google.Chrome", "google chrome", "google chrome beta"),
            (
                "ClashVergeRev.ClashVergeRev",
                "clash verge",
                "clash for windows",
            ),
            (
                "Microsoft.VisualStudioCode",
                "microsoft visual studio code (user)",
                "microsoft visual studio code insiders",
            ),
            ("7zip.7zip", "7-zip 26.06 (x64)", "7-zip sdk"),
        ] {
            let p = list.iter().find(|p| p.id == id).unwrap();
            assert!(matches(p, yes));
            assert!(!matches(p, no));
        }
    }
}
