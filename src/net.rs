//! Asking devices and servers in the home network, and keeping their keys.

use std::io::{Error, Result};
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

use serde_json::Value;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};
use windows::core::{HSTRING, PCWSTR, w};

struct Handle(*mut std::ffi::c_void);
impl Handle {
    fn new(h: *mut std::ffi::c_void) -> windows::core::Result<Self> {
        if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Self(h)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP gave out, closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Asks a web server; the answer's status and content.
pub fn send(method: &str, url: &str, headers: Option<&str>, body: Option<&[u8]>) -> windows::core::Result<(u32, Vec<u8>)> {
    let url = HSTRING::from(url);
    let mut parts = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, dwExtraInfoLength: u32::MAX, ..Default::default() };
    // SAFETY: the strings outlive the calls, and `parts` points into `url`; buffers are passed with their sizes.
    unsafe {
        WinHttpCrackUrl(&url, 0, &mut parts)?;
        let host = HSTRING::from_wide(std::slice::from_raw_parts(parts.lpszHostName.0, parts.dwHostNameLength as usize));
        let session = Handle::new(WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000)?;
        let connection = Handle::new(WinHttpConnect(session.0, &host, parts.nPort, 0))?;
        let flags = if parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let request = Handle::new(WinHttpOpenRequest(connection.0, &HSTRING::from(method), PCWSTR(parts.lpszUrlPath.0), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        let headers: Option<Vec<u16>> = headers.map(|h| h.encode_utf16().collect());
        // An empty slice points nowhere, which WinHTTP would read from all the same.
        let (sent, body) = (headers.as_deref().filter(|h| !h.is_empty()), body.filter(|b| !b.is_empty()));
        let size = body.map_or(0, |b| b.len() as u32);
        if headers.is_some() {
            // What the headers say is for this address only.
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never))?;
        }
        WinHttpSendRequest(request.0, sent, body.map(|b| b.as_ptr() as _), size, size, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as _), &mut len, std::ptr::null_mut())?;
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut n = 0;
            WinHttpReadData(request.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n)?;
            if n == 0 || body.len() > 8 << 20 {
                return Ok((status, body));
            }
            body.extend_from_slice(&buf[..n as usize]);
        }
    }
}

/// For test/run.py, which plays every device on this PC: where to ask instead of everywhere.
fn stand_in() -> Option<Ipv4Addr> {
    std::env::var("AMBIENCE_NET").ok()?.parse().ok()
}

/// A socket on this PC's way out of the house. Connecting UDP sends nothing, and the
/// address is one set aside for examples.
fn socket() -> Result<(UdpSocket, Ipv4Addr)> {
    let own = if let Some(here) = stand_in() {
        here
    } else {
        let probe = UdpSocket::bind("0.0.0.0:0")?;
        probe.connect("192.0.2.1:9")?;
        match probe.local_addr()?.ip() {
            std::net::IpAddr::V4(own) => own,
            _ => return Err(Error::other("no home network")),
        }
    };
    let socket = UdpSocket::bind((own, 0))?;
    socket.set_broadcast(true)?;
    Ok((socket, own))
}

/// Sends `ask` to everyone (`to`: the group for multicast) a few times and hands on the answers,
/// until one is what was looked for (`true`) or about two seconds are over.
pub fn call_out(ask: &[u8], to: Option<Ipv4Addr>, port: u16, each: &mut dyn FnMut(&[u8], std::net::IpAddr) -> bool) -> Result<bool> {
    let (socket, own) = socket()?;
    let [a, b, c, _] = own.octets();
    let to = match (stand_in(), to) {
        (Some(here), _) => vec![here],
        (_, Some(group)) => vec![group],
        // Not every router passes on the first.
        _ => vec![Ipv4Addr::BROADCAST, Ipv4Addr::new(a, b, c, 255)],
    };
    socket.set_read_timeout(Some(Duration::from_millis(450)))?;
    let mut buf = [0; 4096];
    for _ in 0..4 {
        for to in &to {
            socket.send_to(ask, (*to, port))?;
        }
        while let Ok((n, from)) = socket.recv_from(&mut buf) {
            if each(&buf[..n], from.ip()) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// ---------------------------------------------------------------- keys

fn blob(b: &mut [u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_mut_ptr() }
}

/// SAFETY: `out` has to come from one of the two calls here.
unsafe fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        v
    }
}

/// Keeps a value where only this Windows user can open it.
pub fn seal(name: &str, value: &Value) -> Result<()> {
    let mut plain = value.to_string().into_bytes();
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input outlives the call, and the output is freed as documented.
    let sealed = unsafe {
        CryptProtectData(&blob(&mut plain), None, None, None, None, 0, &mut out)?;
        taken(out)
    };
    std::fs::write(crate::beside(name), sealed)
}

pub fn unseal(name: &str) -> Result<Value> {
    let mut sealed = std::fs::read(crate::beside(name))?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `seal`.
    let plain = unsafe {
        CryptUnprotectData(&blob(&mut sealed), None, None, None, None, 0, &mut out).map_err(|_| Error::other(format!("{name} was made by another Windows user")))?;
        taken(out)
    };
    Ok(serde_json::from_slice(&plain)?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sealed_value_opens_again_and_isn_t_readable() {
        let name = "test-seal.dat";
        super::seal(name, &serde_json::json!({"key": "abcdef"})).unwrap();
        let raw = std::fs::read(crate::beside(name)).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"abcdef"));
        assert_eq!(super::unseal(name).unwrap()["key"], "abcdef");
        std::fs::remove_file(crate::beside(name)).unwrap();
    }
}
