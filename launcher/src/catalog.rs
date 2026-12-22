use crate::{http, Result};
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub(crate) struct App {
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
