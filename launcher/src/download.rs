use crate::{err, http, App, Result};
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::PathBuf};

pub(crate) fn download(p: &App, base: &str, report: &mut impl FnMut(String)) -> Result<PathBuf> {
    verified(
        base,
        &format!("files/{}", p.file),
        &p.file,
        &p.sha256,
        report,
    )
}

pub(crate) fn verified(
    base: &str,
    resource: &str,
    name: &str,
    sha256: &str,
    report: &mut impl FnMut(String),
) -> Result<PathBuf> {
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("安装包校验值无效，已停止下载".into());
    }
    let dir = env::temp_dir().join(format!(
        "NewPC-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).map_err(err)?;
    let path = dir.join(name);
    let mut file = fs::File::create_new(&path).map_err(err)?;
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut mb = usize::MAX;
    let result = http::get(base, resource, 1 << 31, |buf| {
        file.write_all(buf).map_err(err)?;
        hash.update(buf);
        total += buf.len();
        if total >> 20 != mb {
            mb = total >> 20;
            report(format!("已下载 {mb} MiB"))
        }
        Ok(())
    });
    drop(file);
    let check = result.and_then(|_| {
        if format!("{:x}", hash.finalize()).eq_ignore_ascii_case(sha256) {
            Ok(())
        } else {
            Err("SHA256 不匹配，已阻止运行".into())
        }
    });
    if check.is_err() {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }
    check.map(|_| path)
}
