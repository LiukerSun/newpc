use crate::{http, SERVER};

fn version(tag: &str) -> Option<[u64; 5]> {
    let (core, build) = tag.strip_prefix('v')?.split_once("-build.")?;
    fn numbers<const N: usize>(s: &str) -> Option<[u64; N]> {
        let mut parts = s.split('.');
        let mut out = [0; N];
        for part in &mut out {
            *part = parts.next()?.parse().ok()?;
        }
        parts.next().is_none().then_some(out)
    }
    let [major, minor, patch] = numbers(core)?;
    let [run, attempt] = numbers(build)?;
    Some([major, minor, patch, run, attempt])
}

pub fn available() -> Option<String> {
    let mut bytes = Vec::new();
    http::get(SERVER, "release.json", 4096, |chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })
    .ok()?;
    let data: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let tag = data.get("tag")?.as_str()?;
    let current = format!(
        "v{}-build.{}.{}",
        env!("CARGO_PKG_VERSION"),
        option_env!("GITHUB_RUN_NUMBER").unwrap_or("0"),
        option_env!("GITHUB_RUN_ATTEMPT").unwrap_or("0")
    );
    (version(tag)? > version(&current)?).then(|| tag.to_owned())
}

#[test]
fn release_order() {
    assert!(version("v3.10.0-build.1.1") > version("v3.9.0-build.99.1"));
    assert!(version("v3.5.0-build.10.2") > version("v3.5.0-build.10.1"));
    assert_eq!(version("v3.5.0-beta"), None);
    assert_eq!(version("v3.5.0-build.1.1.1"), None);
}
