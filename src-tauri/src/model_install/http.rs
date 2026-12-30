//! HTTPS GET through Windows' WinHTTP stack, including system proxy and trust settings.
//! Only fixed project routes can be requested. Do not send cookies or credentials.
use super::*;
use std::{
    ffi::c_void,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn open(value: *mut c_void) -> Result<Self> {
        if value.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self(value))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn ok(result: i32) -> Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub(super) fn response_start(
    status: u32,
    range: Option<&str>,
    length: Option<u64>,
    requested: u64,
    total: u64,
) -> Result<u64> {
    ensure!(requested < total, "下载起点无效");
    let start = match status {
        200 => 0,
        206 => {
            let expected = format!("bytes {requested}-{}/{total}", total - 1);
            ensure!(
                range.is_some_and(|r| r.trim().eq_ignore_ascii_case(&expected)),
                "镜像返回了错误的续传位置"
            );
            requested
        }
        _ => bail!("镜像暂不可用（HTTP {status}）"),
    };
    ensure!(
        length.is_none_or(|n| n == total - start),
        "服务器返回的文件大小不符"
    );
    Ok(start)
}

pub(super) struct Response {
    // WinHTTP releases child handles before the owning session.
    request: Handle,
    _connection: Handle,
    _session: Handle,
    pub(super) start: u64,
}
impl Response {
    fn header(h: &Handle, kind: u32) -> Option<String> {
        let mut data = [0u16; 256];
        let mut bytes = size_of::<[u16; 256]>() as u32;
        if unsafe {
            WinHttpQueryHeaders(
                h.0,
                kind,
                null(),
                data.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            )
        } == 0
        {
            return None;
        }
        String::from_utf16(&data[..(bytes as usize / 2).min(data.len())]).ok()
    }
    pub(super) fn get(host: &str, path: &str, start: u64, total: u64) -> Result<Self> {
        // WinHTTP defaults forbid secure-to-insecure redirects. Its system TLS
        // verification is never disabled. Release CDNs may issue HTTPS redirects.
        let (session, connection, request) = unsafe {
            let session = Handle::open(WinHttpOpen(
                wide("Sift/1.0 model installer").as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?;
            ok(WinHttpSetTimeouts(session.0, 7000, 10000, 15000, 22000))?;
            let connection = Handle::open(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let request = Handle::open(WinHttpOpenRequest(
                connection.0,
                wide("GET").as_ptr(),
                wide(path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_BYPASS_PROXY_CACHE,
            ))?;
            let disabled = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
            ok(WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disabled).cast(),
                size_of::<u32>() as u32,
            ))?;
            let mut header = "Accept-Encoding: identity\r\n".to_string();
            if start > 0 {
                header.push_str(&format!("Range: bytes={start}-\r\n"));
            }
            let headers = wide(&header);
            ok(WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                null(),
                0,
                0,
                0,
            ))?;
            ok(WinHttpReceiveResponse(request.0, null_mut()))?;
            (session, connection, request)
        };
        let code = Self::header(&request, WINHTTP_QUERY_STATUS_CODE)
            .context("无法确认服务器响应")?
            .trim()
            .parse()?;
        let length = Self::header(&request, WINHTTP_QUERY_CONTENT_LENGTH)
            .map(|s| s.trim().parse::<u64>())
            .transpose()?;
        let range = Self::header(&request, WINHTTP_QUERY_CONTENT_RANGE);
        let start = response_start(code, range.as_deref(), length, start, total)?;
        Ok(Self {
            request,
            _connection: connection,
            _session: session,
            start,
        })
    }
}
impl Read for Response {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        let count = buf.len().min(1024 * 1024) as u32;
        if unsafe { WinHttpReadData(self.request.0, buf.as_mut_ptr().cast(), count, &mut n) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(n as usize)
    }
}
