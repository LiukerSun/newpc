use crate::{err, http, App, Result};
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::PathBuf};

pub(crate) fn download(p: &App, base: &str, report: &mut impl FnMut(String)) -> Result<PathBuf> {
    let dir = env::temp_dir().join(format!(
        "NewPC-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).map_err(err)?;
    let path = dir.join(&p.file);
    let mut file = fs::File::create_new(&path).map_err(err)?;
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut mb = usize::MAX;
    let result = http::get(base, &format!("files/{}", p.file), 1 << 31, |buf| {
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
        if format!("{:x}", hash.finalize()) == p.sha256 {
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
