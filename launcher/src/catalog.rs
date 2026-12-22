use crate::{http, Result};
use serde::Deserialize;

#[derive(Deserialize, Clone, Default)]
pub(crate) struct App {
    // Only local presets may request extra installer switches.
    #[serde(skip)]
    pub(crate) tool: Option<&'static crate::dev::Tool>,
    #[serde(skip)]
    pub(crate) target: Option<String>,
    #[serde(skip)]
    pub(crate) versions: Vec<String>,
    // One JDK can have different runtime and Windows package versions.
    // Keep aliases out of the list of distinct installed runtimes.
    #[serde(skip)]
    pub(crate) jdk_packages: Vec<(String, String)>,
    #[serde(skip)]
    pub(crate) jdks: crate::java::Jdks,
    #[serde(skip)]
    pub(crate) manager: Option<crate::managers::Manager>,
    #[serde(skip)]
    pub(crate) missing_hint: Option<String>,
    #[serde(skip)]
    pub(crate) installed: Option<String>,
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) selected: bool,
    #[serde(default)]
    pub(crate) file: String,
    #[serde(default)]
    pub(crate) sha256: String,
    #[serde(default)]
    pub(crate) url: String,
}
impl App {
    pub(crate) fn installed_version(&self, requested: &str) -> Option<&str> {
        self.versions
            .iter()
            .find(|v| v.as_str() == requested)
            .map(String::as_str)
            .or_else(|| {
                self.jdk_packages
                    .iter()
                    .find(|(_, package)| package == requested)
                    .map(|(runtime, _)| runtime.as_str())
            })
    }
    pub(crate) fn active(&self) -> Option<&str> {
        self.jdks
            .current
            .as_deref()
            .or_else(|| self.manager.as_ref()?.current.as_deref())
    }
    pub(crate) fn can_switch(&self, v: &str) -> bool {
        self.jdks.home(v).is_some() || self.manager.as_ref().is_some_and(|m| m.manages(v))
    }
    pub(crate) fn local_version(&self) -> Option<&str> {
        self.active()
            .or_else(|| self.versions.first().map(String::as_str))
    }
    pub(crate) fn local_status(&self) -> &str {
        self.installed
            .as_deref()
            .or(self.missing_hint.as_deref())
            .unwrap_or("未检测到")
    }
}
pub(crate) fn parse(data: &[u8]) -> Result<Vec<App>> {
    let apps: Vec<App> =
        serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(data))
            .map_err(|e| e.to_string())?;
    let mut ids = std::collections::HashSet::new();
    if apps.len() > 200 {
        return Err("清单超过 200 项".into());
    }
    for p in &apps {
        if p.id.is_empty()
            || p.id.len() > 128
            || !p.id.as_bytes()[0].is_ascii_alphanumeric()
            || !p
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
            || !ids.insert(p.id.to_ascii_lowercase())
            || p.name.trim().is_empty()
            || p.name.chars().any(char::is_control)
        {
            return Err("软件名称或 ID 无效或重复".into());
        }
        if !p.file.is_empty()
            && (p.sha256.len() != 64
                || !p.sha256.bytes().all(|c| c.is_ascii_hexdigit())
                || !["exe", "msi", "msix"]
                    .iter()
                    .any(|e| p.file == format!("{}.{e}", p.sha256)))
        {
            return Err(format!("{} 文件名或校验值无效", p.name));
        }
    }
    Ok(apps)
}
pub(crate) fn catalog(base: &str) -> Result<Vec<App>> {
    #[cfg(test)]
    if base.is_empty() {
        return parse(include_bytes!("../../server/apps.json"));
    }
    let mut bytes = vec![];
    http::get(base, "apps-v2.json", 1048576, |b| {
        bytes.extend_from_slice(b);
        Ok(())
    })?;
    parse(&bytes)
}
