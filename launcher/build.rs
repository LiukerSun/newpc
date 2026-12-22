use std::{env, fs::File, path::PathBuf};
use win_resource_builder::{
    resource::{CoffMachine, ResourceFile},
    version_info::{Version, VersionInfo},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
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
            .company_name("NewPC")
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
