//! Magic Home LED controllers (also sold under many other names), straight over the network.

use std::collections::HashMap;
use std::io::{Error, Read, Result, Write};
use std::net::{IpAddr, TcpStream};
use std::time::{Duration, Instant};

use crate::art::Px;
use crate::colour::{led, spot};
use crate::lamps::Lamp;
use crate::net;

/// A colour takes this long to come in.
const FADE: f32 = 1.4;

pub struct Strip(TcpStream);

/// A strip has one colour at a time: it goes round the cover, once in 48 s.
pub struct Drift {
    pub id: String,
    strip: Strip,
    /// `None`: it only goes to `colour` and stays there.
    px: Option<Vec<Px>>,
    colour: Px,
    glide: Option<Glide>,
    bright: u8,
    now: [u8; 3],
    pub angle: f32,
    pub moving: bool,
    last: Instant,
    /// When it was last asked whether it's still on.
    asked: Instant,
}

/// On the way to a song's colours while it's mixed in.
struct Glide {
    from: [u8; 3],
    start: Instant,
    secs: f32,
}

impl Drift {
    #[allow(clippy::too_many_arguments)]
    pub fn new(id: &str, strip: Strip, px: Option<Vec<Px>>, colour: Px, over: Option<f32>, bright: u8, now: [u8; 3], angle: f32, moving: bool) -> Self {
        let glide = over.map(|secs| Glide { from: now, start: Instant::now(), secs });
        Self { id: id.to_owned(), strip, px, colour, glide, bright, now, angle, moving, last: Instant::now(), asked: Instant::now() }
    }

    pub fn busy(&self) -> bool {
        self.moving || self.glide.is_some()
    }

    pub fn go(&mut self, on: bool) {
        self.moving = on;
        self.last = Instant::now();
    }

    /// `false`: it was turned off, so it's left alone until the next song.
    pub fn step(&mut self) -> Result<bool> {
        if self.asked.elapsed() > Duration::from_secs(5) {
            self.asked = Instant::now();
            if !is_on(&self.strip.state()?) {
                return Ok(false);
            }
        }
        if self.moving {
            self.angle += self.last.elapsed().as_secs_f32() / 48.0 * std::f32::consts::TAU;
        }
        self.last = Instant::now();
        let to = self.px.as_ref().map_or_else(|| led(self.colour, self.bright), |px| spot(px, 0.5 + 0.36 * self.angle.cos(), 0.5 + 0.36 * self.angle.sin(), self.bright));
        let k = self.glide.as_ref().map_or(1.0, |g| (g.start.elapsed().as_secs_f32() / g.secs.max(0.1)).min(1.0));
        let from = self.glide.as_ref().map_or(to, |g| g.from);
        let to: [u8; 3] = std::array::from_fn(|c| (from[c] as f32 + (to[c] as f32 - from[c] as f32) * k).round() as u8);
        // At most a little each step: also what takes it there from the song's first colour.
        let most = if self.glide.is_some() { 12 } else { 3 };
        let new = std::array::from_fn(|c| (self.now[c] as i32 + (to[c] as i32 - self.now[c] as i32).clamp(-most, most)) as u8);
        if new != self.now {
            self.now = new;
            self.strip.send(&colour(new, false))?;
        }
        if new == to && k >= 1.0 {
            self.glide = None;
        }
        Ok(self.px.is_some() || self.glide.is_some())
    }
}

pub fn is_on(state: &[u8; 14]) -> bool {
    state[2] == 0x23
}

/// A colour for the strip; `stay`: written to its memory, else only shown (its flash wears).
fn colour([r, g, b]: [u8; 3], stay: bool) -> [u8; 7] {
    [if stay { 0x31 } else { 0x41 }, r, g, b, 0, 0, 0x0F]
}

pub fn restore(was: &[u8]) -> Vec<u8> {
    match was[3] {
        // One of its own effects, at its speed.
        effect @ 0x25..=0x38 => vec![0x61, effect, was[5], 0x0F],
        _ => {
            let mut c = colour([was[6], was[7], was[8]], true);
            c[4] = was[9];
            c.to_vec()
        }
    }
}

impl Strip {
    pub fn find(mac: &str, found: &mut HashMap<String, IpAddr>) -> Result<Self> {
        let open = |ip: IpAddr| -> Result<Self> {
            let s = TcpStream::connect_timeout(&(ip, 5577).into(), Duration::from_secs(2))?;
            s.set_read_timeout(Some(Duration::from_secs(2)))?;
            s.set_write_timeout(Some(Duration::from_secs(2)))?;
            s.set_nodelay(true)?;
            Ok(Self(s))
        };
        if let Some(ip) = found.get(mac)
            && let Ok(s) = open(*ip)
        {
            return Ok(s);
        }
        let ip = look_for(mac)?;
        found.insert(mac.to_owned(), ip);
        open(ip)
    }

    pub fn send(&mut self, command: &[u8]) -> Result<()> {
        let mut all = command.to_vec();
        all.push(command.iter().fold(0, |a, b| a.wrapping_add(*b)));
        self.0.write_all(&all)
    }

    pub fn state(&mut self) -> Result<[u8; 14]> {
        self.send(&[0x81, 0x8A, 0x8B])?;
        let mut s = [0; 14];
        self.0.read_exact(&mut s)?;
        if s[0] == 0x81 { Ok(s) } else { Err(Error::other("unexpected answer")) }
    }

    pub fn fade(&mut self, from: [u8; 3], to: [u8; 3]) -> Result<()> {
        let start = Instant::now();
        loop {
            let k = (start.elapsed().as_secs_f32() / FADE).min(1.0);
            self.send(&colour(std::array::from_fn(|c| (from[c] as f32 + (to[c] as f32 - from[c] as f32) * k).round() as u8), false))?;
            if k >= 1.0 {
                // Closed too early, it drops what it hasn't read yet.
                std::thread::sleep(Duration::from_millis(100));
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
}

/// The question every controller answers with "address,MAC,model".
const ASK: &[u8] = b"HF-A11ASSISTHREAD";

fn mac_of(answer: &[u8]) -> Option<String> {
    let mac = String::from_utf8_lossy(answer).split(',').nth(1)?.trim().to_uppercase();
    (mac.len() == 12 && mac.bytes().all(|b| b.is_ascii_hexdigit())).then_some(mac)
}

fn look_for(mac: &str) -> Result<IpAddr> {
    let mut at = None;
    net::call_out(ASK, None, 48899, &mut |answer, from| {
        let it = mac_of(answer).is_some_and(|m| m.eq_ignore_ascii_case(mac));
        if it {
            at = Some(from);
        }
        it
    })?;
    at.ok_or_else(|| Error::other("not found in the home network"))
}

/// Every controller that answers.
pub fn lamps() -> Result<Vec<Lamp>> {
    let mut all: Vec<Lamp> = Vec::new();
    net::call_out(ASK, None, 48899, &mut |answer, _| {
        if let Some(mac) = mac_of(answer) {
            let id = format!("magichome.{mac}");
            if !all.iter().any(|l| l.id == id) {
                all.push(Lamp { id, name: format!("Magic Home {}", &mac[6..]) });
            }
        }
        false
    })?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_gets_its_colour_or_effect_back() {
        let state = |mode| [0x81, 0x33, 0x23, mode, 0x23, 0x17, 245, 245, 200, 0, 8, 0, 0, 0];
        assert_eq!(restore(&state(0x61)), [0x31, 245, 245, 200, 0, 0, 0x0F]);
        assert_eq!(restore(&state(0x25)), [0x61, 0x25, 0x17, 0x0F]);
    }

    #[test]
    fn only_controllers_answers_count() {
        assert_eq!(mac_of(b"10.0.0.7,aabbccddeeff,AK001-ZJ2101").as_deref(), Some("AABBCCDDEEFF"));
        assert_eq!(mac_of(b"HF-A11ASSISTHREAD"), None);
        assert_eq!(mac_of(b"a,b,c"), None);
    }
}
