//! The lamps that take on the song's colour. One that's off stays off; what each showed before
//! is kept (on disk too) and put back.
//!
//! One thread, asleep until there's a new colour, or stepping a strip slowly through the
//! cover's colours.

use std::collections::HashMap;
use std::io::{Error, Result};
use std::net::IpAddr;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::art::Px;
use crate::colour::led;
use crate::home::Home;
use crate::magic_home::{self, Drift, Strip};
use crate::nanoleaf::{self, Panels};

const LIST: &str = "lamps.txt";
pub const BEFORE: &str = "lamps-before.json";
/// Seconds a new colour takes to come in.
pub const FADE: f32 = 1.4;
pub const MOST: usize = 80;

#[derive(Clone, PartialEq, Debug)]
pub struct Lamp {
    /// "light.…" (Home Assistant), "magichome.<MAC>" or "nanoleaf.<name>".
    pub id: String,
    pub name: String,
}

/// The lamps found so far; the names in the file may be changed by hand.
pub fn list() -> Vec<Lamp> {
    read_list(&std::fs::read_to_string(crate::beside(LIST)).unwrap_or_default())
}

fn read_list(text: &str) -> Vec<Lamp> {
    let known = |id: &str| ["light.", "magichome.", "nanoleaf."].iter().any(|k| id.starts_with(k));
    let lines = text.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('='));
    lines.map(|(id, name)| Lamp { id: id.trim().to_owned(), name: name.trim().to_owned() }).filter(|l| known(&l.id)).take(MOST).collect()
}

/// Looks everywhere for lamps and adds the new ones to the list. How many were new, and what
/// went wrong with Home Assistant, if it's connected.
pub fn search() -> (usize, Option<Error>) {
    let mut found = Vec::new();
    let mut wrong = None;
    for (what, r) in [("Nanoleaf", nanoleaf::lamps()), ("Magic Home", magic_home::lamps())] {
        match r {
            Ok(l) => found.extend(l),
            Err(e) => crate::log(&format!("search, {what}: {e}")),
        }
    }
    if crate::home::connected() {
        match Home::open().and_then(|h| h.lamps()) {
            Ok(l) => found.extend(l),
            Err(e) => {
                crate::log(&format!("search, Home Assistant: {e}"));
                wrong = Some(e);
            }
        }
    }
    let mut all = list();
    let before = all.len();
    for lamp in found {
        if !all.iter().any(|l| l.id == lamp.id) {
            all.push(lamp);
        }
    }
    all.truncate(MOST);
    let new = all.len() - before;
    if new > 0 {
        let text: String = all.iter().map(|l| format!("{} = {}\r\n", l.id, l.name.replace(['\r', '\n'], " "))).collect();
        if let Err(e) = std::fs::write(crate::beside(LIST), text) {
            crate::log(&format!("{LIST}: {e}"));
        }
    }
    (new, wrong)
}

pub struct Want {
    /// The lamps that follow; any other is given back what it showed.
    pub on: Vec<String>,
    /// `None`: nothing plays any more, all of them are.
    pub colour: Option<Px>,
    /// The cover's picture (`Art::px`), for lamps to show more than one colour of it.
    pub px: Option<Vec<Px>>,
    pub playing: bool,
    /// Seconds the change takes while one song is mixed into the next.
    pub over: Option<f32>,
    /// Percent of each lamp's own brightness.
    pub bright: u8,
    /// Do it even if nothing seems to have changed.
    pub again: bool,
    /// Told when it's done, for the end of the program.
    pub done: Option<Sender<()>>,
}

pub fn start() -> Sender<Want> {
    let (tx, rx) = channel();
    std::thread::Builder::new().name("lamps".into()).stack_size(256 << 10).spawn(move || run(rx)).expect("a thread");
    tx
}

/// What each lamp showed before, by its id.
type Before = HashMap<String, Value>;
type Found = HashMap<String, IpAddr>;

fn run(rx: Receiver<Want>) {
    let mut before: Before = std::fs::read(crate::beside(BEFORE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut found = Found::new();
    // Strips on their way through the cover's colours.
    let mut drifts: Vec<Drift> = Vec::new();
    let mut last: Option<(Vec<String>, Option<Px>, Option<Vec<Px>>, u8)> = None;
    // Panels that go on from a mix as usual once it's over.
    let mut later: Option<(Instant, Vec<String>, Px, Option<Vec<Px>>, u8)> = None;
    loop {
        let mut want = if later.is_some() || drifts.iter().any(Drift::busy) {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(w) => w,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some((_, ids, colour, px, bright)) = later.take_if(|l| l.0 <= Instant::now()) {
                        for id in ids {
                            if let Err(e) = show(&id, colour, px.as_deref(), bright, None, &mut before, &mut found) {
                                crate::log(&format!("{id}: {e}"));
                            }
                        }
                    }
                    drifts.retain_mut(|d| d.step().inspect_err(|e| crate::log(&format!("{}: {e}", d.id))).unwrap_or(false));
                    continue;
                }
                Err(_) => break,
            }
        } else {
            let Ok(w) = rx.recv() else { break };
            w
        };
        // Songs skipped meanwhile don't matter.
        while want.done.is_none() && let Ok(newer) = rx.try_recv() {
            let (again, over, colour) = (want.again, want.over, want.colour);
            want = newer;
            want.again |= again;
            if want.colour == colour {
                want.over = want.over.or(over);
            }
        }
        // Only paused, or going on.
        let is = (want.on.clone(), want.colour, want.px.clone(), want.bright);
        if want.done.is_none() && !want.again && last.as_ref() == Some(&is) {
            drifts.iter_mut().for_each(|d| d.go(want.playing));
            continue;
        }
        last = Some(is);
        later = None;
        // Where each was, so it goes on from there.
        let angles: HashMap<String, f32> = drifts.drain(..).map(|d| (d.id, d.angle)).collect();
        let follow = |id: &String| want.colour.is_some() && want.on.contains(id);
        for id in before.keys().filter(|id| !follow(id)).cloned().collect::<Vec<_>>() {
            match give_back(&id, &before[&id], &mut found) {
                Ok(()) => {
                    before.remove(&id);
                    keep(&before);
                }
                Err(e) => crate::log(&format!("{id}, giving back: {e}")),
            }
        }
        if let Some(colour) = want.colour {
            for id in &want.on {
                match show(id, colour, want.px.as_deref(), want.bright, want.over, &mut before, &mut found) {
                    Ok(Some((strip, bright, now))) => {
                        drifts.push(Drift::new(id, strip, want.px.clone(), colour, want.over, bright, now, angles.get(id).copied().unwrap_or(0.0), want.playing));
                    }
                    Ok(None) => {}
                    Err(e) => crate::log(&format!("{id}: {e}")),
                }
            }
            let panels: Vec<String> = want.on.iter().filter(|id| id.starts_with("nanoleaf.")).cloned().collect();
            later = want.over.filter(|_| !panels.is_empty()).map(|secs| (Instant::now() + Duration::from_secs_f32(secs), panels, colour, want.px, want.bright));
        }
        if let Some(done) = want.done {
            let _ = done.send(());
        }
    }
}

fn keep(before: &Before) {
    let path = crate::beside(BEFORE);
    let r = if before.is_empty() { std::fs::remove_file(path) } else { std::fs::write(path, json!(before).to_string()) };
    if let Err(e) = r {
        crate::log(&format!("{BEFORE}: {e}"));
    }
}

/// Puts the colour on a lamp. A strip that's to go through the cover's colours comes back,
/// with its brightness and the colour it has.
fn show(id: &str, colour: Px, px: Option<&[Px]>, percent: u8, over: Option<f32>, before: &mut Before, found: &mut Found) -> Result<Option<(Strip, u8, [u8; 3])>> {
    let mut remember = |state: Value| {
        if !before.contains_key(id) {
            before.insert(id.to_owned(), state);
            keep(before);
        }
        before[id].clone()
    };
    if let Some(mac) = id.strip_prefix("magichome.") {
        let mut strip = Strip::find(mac, found)?;
        let now = strip.state()?;
        if !magic_home::is_on(&now) {
            return Ok(None);
        }
        let was = bytes(&remember(json!(now)));
        // As bright as it was; an effect or plain white LEDs say nothing about that.
        let bright = was.get(6..9).filter(|_| matches!(was[3], 0x61 | 0x62)).and_then(|c| c.iter().max().copied()).filter(|&m| m > 0).unwrap_or(200);
        let bright = (bright as u32 * percent as u32 / 100).max(3) as u8;
        // 0x62: a colour only shown, as from here.
        let from = if matches!(now[3], 0x61 | 0x62) { [now[6], now[7], now[8]] } else { [0; 3] };
        if over.is_some() {
            // Slowly, by `Drift::step`.
            return Ok(Some((strip, bright, from)));
        }
        let to = led(colour, bright);
        strip.fade(from, to)?;
        return Ok(px.map(|_| (strip, bright, to)));
    }
    if id.starts_with("nanoleaf.") {
        let panels = Panels::open(id, found)?;
        if let Some(now) = panels.state()? {
            panels.show(colour, px, &remember(now), percent, FADE, over)?;
        }
        return Ok(None);
    }
    let home = Home::open()?;
    if let Some(now) = home.state(id)? {
        home.show(id, colour, &remember(now), percent, over.unwrap_or(FADE))?;
    }
    Ok(None)
}

fn give_back(id: &str, was: &Value, found: &mut Found) -> Result<()> {
    if let Some(mac) = id.strip_prefix("magichome.") {
        let was = bytes(was);
        let mut strip = Strip::find(mac, found)?;
        if was.len() != 14 || !magic_home::is_on(&strip.state()?) {
            return Ok(());
        }
        strip.send(&magic_home::restore(&was))?;
        // Closed too early, it drops what it hasn't read yet.
        std::thread::sleep(Duration::from_millis(100));
        return Ok(());
    }
    if id.starts_with("nanoleaf.") {
        let panels = Panels::open(id, found)?;
        return if panels.state()?.is_some() { panels.give_back(was) } else { Ok(()) };
    }
    let home = Home::open()?;
    if home.state(id)?.is_some() { home.give_back(id, was) } else { Ok(()) }
}

fn bytes(v: &Value) -> Vec<u8> {
    v.as_array().into_iter().flatten().map(|v| v.as_u64().unwrap_or(0) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_leaves_out_what_isn_t_a_lamp() {
        let l = read_list("\u{feff}# a = b\nlight.x = One\nswitch.y = No\nmagichome.AB = Two\nnonsense\nnanoleaf.P = Three");
        assert_eq!(l.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["One", "Two", "Three"]);
    }
}
