use std::{
    env,
    fs::{self, File},
    path::PathBuf,
};
use win_resource_builder::{
    resource::{CoffMachine, ResourceFile},
    version_info::{Version, VersionInfo},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
    for key in [
        "NEWPC_SERVER",
        "NEWPC_PUBLISHER",
        "GITHUB_ACTIONS",
        "GITHUB_EVENT_PATH",
        "GITHUB_REPOSITORY",
        "GITHUB_EVENT_NAME",
        "GITHUB_REF",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    // Only public build parameters go into the binary. No service credentials.
    let local =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../client.local.json");
    println!("cargo:rerun-if-changed={}", local.display());
    let ci = env::var("GITHUB_ACTIONS").as_deref() == Ok("true");
    let settings: serde_json::Value = if ci
        && env::var("GITHUB_REF").as_deref() == Ok("refs/heads/main")
        && matches!(
            env::var("GITHUB_EVENT_NAME").as_deref(),
            Ok("push" | "workflow_dispatch")
        ) {
        // On publication, take the API base from the repository's Website setting.
        // Ignore pull requests, event inputs, and files in the checkout.
        let path = env::var("GITHUB_EVENT_PATH")?;
        println!("cargo:rerun-if-changed={path}");
        let event: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
        let repo = &event["repository"];
        if repo["full_name"] != env::var("GITHUB_REPOSITORY")? {
            return Err("Release repository mismatch".into());
        }
        serde_json::json!({"NEWPC_SERVER":repo["homepage"],"NEWPC_PUBLISHER":repo["owner"]["login"]})
    } else if !ci && local.try_exists()? {
        serde_json::from_slice(&fs::read(local)?)?
    } else {
        serde_json::Value::Null
    };
    let setting = |name: &str, default: &str| {
        env::var(name)
            .ok()
            .or_else(|| settings[name].as_str().map(str::to_owned))
            .unwrap_or_else(|| default.to_owned())
    };
    let server = setting("NEWPC_SERVER", "");
    let publisher = setting("NEWPC_PUBLISHER", "NewPC");
    if publisher.trim().is_empty()
        || publisher.len() > 100
        || publisher.chars().any(char::is_control)
    {
        return Err("Invalid NEWPC_PUBLISHER".into());
    }
    if server.chars().any(char::is_control) {
        return Err("Invalid NEWPC_SERVER".into());
    }
    let server = server.trim_end_matches('/');
    if server.is_empty() {
        if ci && env::var("PROFILE").as_deref() == Ok("release") {
            return Err("Set NEWPC_SERVER before publishing".into());
        }
        println!("cargo:warning=No NEWPC_SERVER configured. Catalog and self-update disabled.");
    } else if !valid_server(server) {
        return Err("NEWPC_SERVER must be a plain HTTPS origin and optional path, without credentials or query parameters".into());
    }
    println!("cargo:rustc-env=NEWPC_COMPILED_SERVER={server}");
    println!("cargo:rustc-env=NEWPC_COMPILED_PUBLISHER={publisher}");
    let version = |build| {
        Version::new(
            env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
            env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
            env!("CARGO_PKG_VERSION_PATCH").parse().unwrap(),
            build,
        )
    };
    let build = env::var("GITHUB_RUN_NUMBER")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut resources = ResourceFile::new();
    resources.insert_version_info(
        &VersionInfo::options()
            .company_name(&publisher)
            .file_description("NewPC 安装中心")
            .product_version(version(0))
            .create("NewPC", "NewPC.exe", version(build))?,
    )?;
    let mut path = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if env::var("CARGO_CFG_TARGET_ENV")? == "msvc" {
        path.push("newpc.res");
        resources.write_res(File::create(&path)?)?;
    } else {
        path.push("newpc.o");
        resources.write_coff(File::create(&path)?, CoffMachine::cargo_target()?)?;
    }
    println!("cargo:rustc-link-arg-bin=newpc={}", path.display());
    Ok(())
}

fn valid_server(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let mut parts = rest.split('/');
    let authority = parts.next().unwrap_or_default();
    let host = match authority.split_once(':') {
        Some((host, port))
            if port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|n| n > 0) =>
        {
            host
        }
        Some(_) => return false,
        None => authority,
    };
    host.len() <= 253
        && host.split('.').all(|s| {
            !s.is_empty()
                && s.len() <= 63
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && parts.all(|s| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_~.".contains(&b))
        })
}
