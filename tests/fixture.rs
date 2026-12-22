use std::{env, fs::OpenOptions, io::Write};

fn main() -> std::io::Result<()> {
    #[cfg(inno)]
    std::hint::black_box(b"Inno Setup Setup Data (6.7.0)\0rDlPtS");
    #[cfg(nsis)]
    std::hint::black_box(b"\xef\xbe\xad\xdeNullsoftInst");
    let mut record = OpenOptions::new()
        .create(true)
        .append(true)
        .open(env::var_os("FIXTURE").expect("missing fixture log path"))?;
    let args = env::args().skip(1).collect::<Vec<_>>();
    let line = args.join(" ");
    if env::var_os("FIXTURE_MANAGERS").is_some() {
        // Paths are confined to the test's synthetic manager directories.
        let dir = env::current_dir()?;
        assert!(dir.starts_with(env::var_os("FIXTURE_MANAGERS").unwrap()));
        if args.first().is_some_and(|s| s == "default") {
            std::fs::write(
                dir.join(r"..\..\.rustup\settings.toml"),
                format!("default_toolchain = \"{}\"\n", args[1]),
            )?;
        } else if line == "use 20.12.1" {
            std::fs::write(
                dir.join("settings.txt"),
                format!("path: {}\n", dir.join("v20.12.1").display()),
            )?;
        }
    }
    if let Ok(root) = env::var("FIXTURE_ROOT") {
        if let Some((_, dir)) = line
            .split_once(" /DIR=")
            .or_else(|| line.split_once(" /D="))
        {
            let path = std::path::Path::new(dir);
            assert_eq!(path.parent(), Some(std::path::Path::new(&root)));
            std::fs::create_dir_all(path)?;
            std::fs::write(path.join("installed.txt"), b"ok")?;
        }
    }
    writeln!(record, "{line}")
}
