//! What Aeri is playing, from its "Stream Deck" WebSocket on this PC, and the cover for it.
//! Runs on a thread of its own that sleeps in `read` between messages.

use std::io::{BufReader, Error, Read, Result, Write};
use std::net::TcpStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::art::{Px, SIZE};

/// Aeri's own port; `AERI_PORT` is for test/run.py, which plays Aeri's part.
pub fn port() -> u16 {
    std::env::var("AERI_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(26540)
}

#[derive(Default)]
pub struct Now {
    /// A song is there, playing or paused.
    pub song: bool,
    pub playing: bool,
    /// A new song, until the window takes it.
    pub new: Option<Song>,
}

#[derive(Clone)]
pub struct Song {
    pub id: String,
    /// Its middle square, SIZE x SIZE; `None`: it has none.
    pub cover: Option<Vec<Px>>,
}

pub static NOW: Mutex<Now> = Mutex::new(Now { song: false, playing: false, new: None });

/// A mix into another song, as Aeri's Automix announces it.
#[derive(Clone)]
pub struct Mix {
    pub from: String,
    pub song: Song,
    /// It's heard `wait` seconds after `at`.
    at: Instant,
    wait: f32,
    pub len: f32,
}

impl Mix {
    /// Seconds into it; negative before it.
    pub fn t(&self) -> f32 {
        self.at.elapsed().as_secs_f32() - self.wait
    }
}

/// The mix that's coming or on, till Aeri takes it back.
pub static MIX: Mutex<Option<Mix>> = Mutex::new(None);

#[derive(serde::Deserialize)]
struct MixNews {
    mix: Option<MixWire>,
}

#[derive(serde::Deserialize)]
struct MixWire {
    from: String,
    id: String,
    cover_url: Option<String>,
    #[serde(rename = "in")]
    wait: f32,
    len: f32,
}

enum News {
    Playing(Snapshot),
    Mix(Option<MixWire>, Instant),
}

#[derive(serde::Deserialize)]
struct Snapshot {
    id: Option<String>,
    cover_url: Option<String>,
    playing: bool,
}

/// `msg` is posted to `hwnd` whenever `NOW` changes.
pub fn start(hwnd: HWND, msg: u32) {
    let hwnd = hwnd.0 as usize;
    let tell = move || {
        // SAFETY: posting to a window that may be gone only fails.
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(0), LPARAM(0)) };
    };
    let run = move || {
        // SAFETY: this thread's own COM apartment, for the picture decoder.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut shown: Option<(String, Option<String>)> = None;
        // The next song's cover, fetched ahead of its mix.
        let mut ahead: Option<(String, Vec<Px>)> = None;
        let fetched = |url: &str| cover(url).inspect_err(|e| crate::log(&format!("cover: {e}"))).ok();
        loop {
            let ended = listen(&mut |news| {
                let s = match news {
                    News::Playing(s) => s,
                    News::Mix(m, at) => {
                        let mix = m.map(|m| {
                            if let Some(url) = &m.cover_url
                                && ahead.as_ref().is_none_or(|a| a.0 != *url)
                            {
                                ahead = fetched(url).map(|c| (url.clone(), c));
                            }
                            let cover = m.cover_url.as_ref().and_then(|url| ahead.as_ref().filter(|a| a.0 == *url)).map(|a| a.1.clone());
                            Mix { from: m.from, song: Song { id: m.id, cover }, at, wait: m.wait, len: m.len.max(0.05) }
                        });
                        *MIX.lock().unwrap() = mix;
                        return tell();
                    }
                };
                let song = s.id.map(|id| (id, s.cover_url));
                let mut changed = false;
                if let Some((id, url)) = song.as_ref().filter(|_| song != shown) {
                    let cover = url.as_ref().and_then(|url| ahead.as_ref().filter(|a| a.0 == *url).map(|a| a.1.clone()).or_else(|| fetched(url)));
                    NOW.lock().unwrap().new = Some(Song { id: id.clone(), cover });
                    shown = song.clone();
                    changed = true;
                }
                let mut now = NOW.lock().unwrap();
                changed |= now.song != song.is_some() || now.playing != s.playing;
                (now.song, now.playing) = (song.is_some(), s.playing);
                drop(now);
                if changed {
                    tell();
                }
            });
            *MIX.lock().unwrap() = None;
            let was = {
                let mut now = NOW.lock().unwrap();
                now.playing = false;
                std::mem::take(&mut now.song)
            };
            if was {
                crate::log(&format!("aeri: {ended:?}"));
                tell();
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    };
    std::thread::Builder::new().name("aeri".into()).stack_size(256 << 10).spawn(run).expect("a thread");
}

fn bad(what: &str) -> Error {
    Error::other(what.to_owned())
}

/// Connects and hands every message to `each` until the connection ends.
fn listen(each: &mut dyn FnMut(News)) -> Result<()> {
    let port = port();
    let mut out = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2))?;
    out.write_all(format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: YWVyaS1oaW50ZXJncnVuZA==\r\nSec-WebSocket-Version: 13\r\n\r\n").as_bytes())?;
    let mut input = BufReader::new(out.try_clone()?);
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0];
        input.read_exact(&mut b)?;
        head.push(b[0]);
        if head.len() > 8192 {
            return Err(bad("handshake too long"));
        }
    }
    if !head.starts_with(b"HTTP/1.1 101") {
        return Err(bad("not a WebSocket"));
    }
    // Asks for the mixes, "masked" with zeroes as a client has to; an Aeri without Automix
    // ignores it.
    let ask = br#"{"cmd":"mix","value":true}"#;
    out.write_all(&[&[0x81, 0x80 | ask.len() as u8, 0, 0, 0, 0], &ask[..]].concat())?;
    let mut message = Vec::new();
    loop {
        let (last, kind, data) = frame(&mut input)?;
        match kind {
            0 | 1 => {
                message.extend_from_slice(&data);
                if message.len() > 4 << 20 {
                    return Err(bad("message too long"));
                }
                if last {
                    let news = if message.starts_with(b"{\"mix\"") { serde_json::from_slice::<MixNews>(&message).map(|m| News::Mix(m.mix, Instant::now())) } else { serde_json::from_slice(&message).map(News::Playing) };
                    match news {
                        Ok(n) => each(n),
                        Err(e) => crate::log(&format!("aeri: {e}")),
                    }
                    message.clear();
                }
            }
            8 => return Ok(()),
            // A ping: the same back, "masked" with zeroes as a client has to.
            9 if data.len() < 126 => {
                let mut pong = vec![0x8A, 0x80 | data.len() as u8, 0, 0, 0, 0];
                pong.extend_from_slice(&data);
                out.write_all(&pong)?;
            }
            _ => {}
        }
    }
}

/// One frame from the server: whether it's its message's last, its kind and its data.
fn frame(input: &mut impl Read) -> Result<(bool, u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    input.read_exact(&mut h)?;
    let len = match h[1] {
        126 => {
            let mut l = [0; 2];
            input.read_exact(&mut l)?;
            u16::from_be_bytes(l) as u64
        }
        127 => {
            let mut l = [0; 8];
            input.read_exact(&mut l)?;
            u64::from_be_bytes(l)
        }
        n if n < 126 => n as u64,
        _ => return Err(bad("a masked frame")),
    };
    if len > 4 << 20 {
        return Err(bad("frame too long"));
    }
    let mut data = vec![0; len as usize];
    input.read_exact(&mut data)?;
    Ok((h[0] & 0x80 != 0, h[0] & 0x0F, data))
}

/// Google's covers come in any size: a small one is enough for the colours.
fn sized_url(url: &str) -> String {
    match url.rsplit_once("=w") {
        Some((base, size)) if url.contains("googleusercontent.com/") || url.contains("ggpht.com/") => {
            let rest = size.splitn(3, '-').nth(2).map(|r| format!("-{r}")).unwrap_or_default();
            format!("{base}=w120-h120{rest}")
        }
        _ => url.to_owned(),
    }
}

fn cover(url: &str) -> windows::core::Result<Vec<Px>> {
    if let Some(path) = url.strip_prefix("file:///") {
        return decode(&std::fs::read(path)?);
    }
    decode(&crate::net::send("GET", &sized_url(url), None, None)?.1)
}

/// The picture's middle square. A video's 4:3 thumbnail has black bars above and
/// below, which go too (Aeri's `square_crop_px`).
fn decode(bytes: &[u8]) -> windows::core::Result<Vec<Px>> {
    // SAFETY: plain COM calls; `bytes` outlives the stream, and the buffer has the size passed.
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let picture = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        picture.GetSize(&mut w, &mut h)?;
        let ratio = w as f32 / h.max(1) as f32;
        let side = if ratio > 1.6 { h } else if ratio > 1.2 { h * 3 / 4 } else { w.min(h) }.max(1);
        let clip = factory.CreateBitmapClipper()?;
        clip.Initialize(&picture, &WICRect { X: ((w - side) / 2) as i32, Y: ((h - side) / 2) as i32, Width: side as i32, Height: side as i32 })?;
        let rgb = factory.CreateFormatConverter()?;
        rgb.Initialize(&clip, &GUID_WICPixelFormat24bppRGB, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&rgb, SIZE as u32, SIZE as u32, WICBitmapInterpolationModeFant)?;
        let mut out = vec![0u8; SIZE * SIZE * 3];
        small.CopyPixels(std::ptr::null(), SIZE as u32 * 3, &mut out)?;
        Ok(out.chunks_exact(3).map(|p| [p[0], p[1], p[2]].map(|v| v as f32 / 255.0)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_are_asked_for_small() {
        assert_eq!(sized_url("https://yt3.googleusercontent.com/ab=w544-h544-l90-rj"), "https://yt3.googleusercontent.com/ab=w120-h120-l90-rj");
        assert_eq!(sized_url("https://lh3.googleusercontent.com/ab=w60-h60"), "https://lh3.googleusercontent.com/ab=w120-h120");
        assert_eq!(sized_url("https://i.ytimg.com/vi/x/hqdefault.jpg?a=w1"), "https://i.ytimg.com/vi/x/hqdefault.jpg?a=w1");
    }

    #[test]
    fn frames_of_every_length_are_read() {
        let long = vec![b'x'; 300];
        let mut bytes = vec![0x81, 2, b'h', b'i', 0x01, 126, 1, 44];
        bytes.extend(&long);
        let mut input = &bytes[..];
        assert_eq!(frame(&mut input).unwrap(), (true, 1, b"hi".to_vec()));
        assert_eq!(frame(&mut input).unwrap(), (false, 1, long));
        assert!(frame(&mut input).is_err());
    }
}
