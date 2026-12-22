use super::*;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Networking::WinHttp::*;
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn checked(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}
fn handle(h: *mut c_void) -> Result<Handle> {
    checked(!h.is_null())?;
    Ok(Handle(h))
}
pub fn get(
    base: &str,
    resource: &str,
    limit: u64,
    mut consume: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    if base.is_empty() {
        return Err("此构建未配置软件清单和更新服务。请在编译时设置 NEWPC_SERVER。".into());
    }
    let (scheme, rest) = base.split_once("://").ok_or("服务器地址无效")?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let tls = scheme == "https";
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "端口无效")?),
        None => (authority, if tls { 443 } else { 80 }),
    };
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
        || !(tls || scheme == "http" && matches!(host, "localhost" | "127.0.0.1"))
        || path.contains(['?', '#', '\\'])
    {
        return Err("请填写 HTTPS 服务器地址".into());
    }
    let target = format!("/{resource}").replace("//", "/");
    let target = if path.is_empty() {
        target
    } else {
        format!("/{path}{target}")
    };
    unsafe {
        let session = handle(WinHttpOpen(
            wide("NewPC/3").as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        ))?;
        checked(WinHttpSetTimeouts(session.0, 10000, 15000, 30000, 60000) != 0)?;
        let server = handle(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let req = handle(WinHttpOpenRequest(
            server.0,
            wide("GET").as_ptr(),
            wide(&target).as_ptr(),
            null(),
            null(),
            null(),
            if tls { WINHTTP_FLAG_SECURE } else { 0 },
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        checked(
            WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32).cast(),
                4,
            ) != 0,
        )?;
        checked(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) != 0)?;
        checked(WinHttpReceiveResponse(req.0, null_mut()) != 0)?;
        let mut code = 0u32;
        let mut size = 4;
        checked(
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut code as *mut u32).cast(),
                &mut size,
                null_mut(),
            ) != 0,
        )?;
        if code != 200 {
            return Err(format!("HTTP {code}"));
        }
        let mut buf = [0u8; 65536];
        let mut total = 0;
        loop {
            let mut n = 0;
            checked(
                WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) != 0,
            )?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > limit {
                return Err("文件太大".into());
            }
            consume(&buf[..n as usize])?;
        }
    }
    Ok(())
}
