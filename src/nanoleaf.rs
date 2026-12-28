//! Nanoleaf panels by their own interface in the home network: a colour on every panel, which
//! the panels move by themselves.

use std::collections::HashMap;
use std::io::{Error, Result};
use std::net::{IpAddr, Ipv4Addr};

use serde_json::{Value, json};

use crate::art::Px;
use crate::colour::{hs, spot};
use crate::lamps::Lamp;
use crate::net;

const KEYS: &str = "nanoleaf.dat";
/// Steps the gradient turns through, and seconds for each.
const STEPS: usize = 8;
const STEP_SECS: f32 = 4.0;

fn keys() -> Value {
    net::unseal(KEYS).unwrap_or_else(|_| json!({}))
}

pub fn paired(id: &str) -> bool {
    keys()[id].is_string()
}

/// Asks the panels for a key. They only give one for half a minute after their power button
/// was held down.
pub fn pair(id: &str) -> Result<()> {
    let ip = look_for(id)?;
    let (status, answer) = net::send("POST", &format!("http://{ip}:16021/api/v1/new"), None, Some(b""))?;
    let answer: Value = serde_json::from_slice(&answer).unwrap_or_default();
    let Some(key) = answer["auth_token"].as_str().filter(|_| status == 200) else { return Err(Error::other(format!("the panels give no key ({status})"))) };
    let mut keys = keys();
    keys[id] = json!(key);
    net::seal(KEYS, &keys)
}

/// The question for "_nanoleafapi._tcp.local" (mDNS), answered to whoever asked.
fn question() -> Vec<u8> {
    let mut ask = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in ["_nanoleafapi", "_tcp", "local"] {
        ask.push(part.len() as u8);
        ask.extend_from_slice(part.as_bytes());
    }
    ask.extend_from_slice(&[0, 0, 12, 0x80, 1]);
    ask
}

/// The panels' name in an answer: the first PTR record's.
fn name_in(answer: &[u8]) -> Option<String> {
    let two = |i: usize| Some(u16::from_be_bytes([*answer.get(i)?, *answer.get(i + 1)?]));
    // Past a name, which may end in a pointer to an earlier one.
    let past = |mut i: usize| loop {
        match *answer.get(i)? as usize {
            0 => return Some(i + 1),
            n if n >= 0xC0 => return Some(i + 2),
            n => i += n + 1,
        }
    };
    let mut i = 12;
    for _ in 0..two(4)? {
        i = past(i)? + 4;
    }
    for _ in 0..two(6)? {
        i = past(i)?;
        let (kind, len) = (two(i)?, two(i + 8)? as usize);
        i += 10;
        if kind == 12 {
            let n = *answer.get(i)? as usize;
            let name = String::from_utf8_lossy(answer.get(i + 1..i + 1 + n)?).into_owned();
            // Some other device answering the same question for something else.
            return answer.windows(12).any(|w| w == b"_nanoleafapi").then_some(name);
        }
        i += len;
    }
    None
}

fn id_of(name: &str) -> String {
    format!("nanoleaf.{}", name.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
}

const GROUP: Option<Ipv4Addr> = Some(Ipv4Addr::new(224, 0, 0, 251));

fn look_for(id: &str) -> Result<IpAddr> {
    let mut at = None;
    net::call_out(&question(), GROUP, 5353, &mut |answer, from| {
        let it = name_in(answer).is_some_and(|n| id_of(&n) == id);
        if it {
            at = Some(from);
        }
        it
    })?;
    at.ok_or_else(|| Error::other("not found in the home network"))
}

/// Every set of panels that answers.
pub fn lamps() -> Result<Vec<Lamp>> {
    let mut all: Vec<Lamp> = Vec::new();
    net::call_out(&question(), GROUP, 5353, &mut |answer, _| {
        if let Some(name) = name_in(answer)
            && !all.iter().any(|l| l.id == id_of(&name))
        {
            all.push(Lamp { id: id_of(&name), name });
        }
        false
    })?;
    Ok(all)
}

pub struct Panels {
    /// With the key in it: never logged.
    base: String,
}

impl Panels {
    pub fn open(id: &str, found: &mut HashMap<String, IpAddr>) -> Result<Self> {
        let keys = keys();
        let Some(key) = keys[id].as_str() else { return Err(Error::other("not paired yet")) };
        let at = |ip: &IpAddr| Self { base: format!("http://{ip}:16021/api/v1/{key}") };
        if let Some(panels) = found.get(id).map(at)
            && panels.get("/state/on").is_ok()
        {
            return Ok(panels);
        }
        let ip = look_for(id)?;
        found.insert(id.to_owned(), ip);
        Ok(at(&ip))
    }

    fn get(&self, path: &str) -> Result<Value> {
        let (status, answer) = net::send("GET", &format!("{}{path}", self.base), Some(""), None)?;
        if status == 200 { Ok(serde_json::from_slice(&answer)?) } else { Err(Error::other(format!("the panels answer {status}"))) }
    }

    fn put(&self, path: &str, what: &Value) -> Result<()> {
        let (status, _) = net::send("PUT", &format!("{}{path}", self.base), Some("Content-Type: application/json\r\n"), Some(what.to_string().as_bytes()))?;
        if (200..300).contains(&status) { Ok(()) } else { Err(Error::other(format!("the panels answer {status}"))) }
    }

    /// What they show now; `None` when they're off.
    pub fn state(&self) -> Result<Option<Value>> {
        let mut now = self.get("/state")?;
        if now["on"]["value"] != true {
            return Ok(None);
        }
        now["effect"] = self.get("/effects/select")?;
        Ok(Some(now))
    }

    /// The song's colour, or with `px` the cover's colours across the panels, slowly turning. With `over`
    /// they go there once in that many seconds and stay.
    pub fn show(&self, colour: Px, px: Option<&[Px]>, was: &Value, percent: u8, seconds: f32, over: Option<f32>) -> Result<()> {
        let bright = (was["brightness"]["value"].as_f64().unwrap_or(100.0) * percent as f64 / 100.0).round().max(1.0) as u8;
        // Before the colours, so those don't start glaring.
        self.put("/state", &json!({ "brightness": { "value": bright, "duration": seconds.round() as u8 } }))?;
        let plain = over.map(|_| vec![colour; crate::art::SIZE * crate::art::SIZE]);
        let Some(px) = px.or(plain.as_deref()) else {
            let [h, s] = hs(colour);
            return self.put("/state", &json!({ "hue": { "value": h as u16 }, "sat": { "value": s as u16 } }));
        };
        let panels = panels(&self.get("/panelLayout/layout")?);
        if panels.is_empty() {
            return Err(Error::other("no panels reported"));
        }
        self.put("/effects", &json!({ "write": { "command": "display", "version": "1.0", "animType": "custom", "animData": steps(&panels, px, over), "loop": over.is_none(), "palette": [] } }))
    }

    pub fn give_back(&self, was: &Value) -> Result<()> {
        back(was).iter().try_for_each(|(path, what)| self.put(path, what))
    }
}

/// The calls that bring back an effect or a colour, and the brightness.
fn back(was: &Value) -> Vec<(&'static str, Value)> {
    // "*Solid*" and the like stand for no effect of its own.
    let effect = was["effect"].as_str().filter(|e| was["colorMode"] == "effect" && !e.is_empty() && !e.starts_with('*'));
    let first = match effect {
        Some(e) => ("/effects", json!({ "select": e })),
        None if was["colorMode"] == "ct" => ("/state", json!({ "ct": { "value": was["ct"]["value"] } })),
        None => ("/state", json!({ "hue": { "value": was["hue"]["value"] }, "sat": { "value": was["sat"]["value"] } })),
    };
    vec![first, ("/state", json!({ "brightness": { "value": was["brightness"]["value"] } }))]
}

/// Each panel's id and place, 0..1 across and down.
fn panels(layout: &Value) -> Vec<(u64, f32, f32)> {
    let all: Vec<(u64, f32, f32)> = layout["positionData"]
        .as_array()
        .into_iter()
        .flatten()
        // 1 is the microphone module, 12 the controller: no light.
        .filter(|p| !matches!(p["shapeType"].as_u64(), Some(1 | 12)))
        .filter_map(|p| Some((p["panelId"].as_u64().filter(|&id| id != 0)?, p["x"].as_f64()? as f32, p["y"].as_f64()? as f32)))
        .collect();
    let range = |f: &dyn Fn(&(u64, f32, f32)) -> f32| all.iter().map(f).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((x0, x1), (y0, y1)) = (range(&|p| p.1), range(&|p| p.2));
    // The same scale both ways, so a row of panels stays a row through the middle.
    let size = (x1 - x0).max(y1 - y0).max(1.0);
    all.iter().map(|&(id, x, y)| (id, 0.5 + (x - (x0 + x1) / 2.0) / size, 0.5 - (y - (y0 + y1) / 2.0) / size)).collect()
}

fn steps(panels: &[(u64, f32, f32)], px: &[Px], over: Option<f32>) -> String {
    let count = if over.is_some() { 1 } else { STEPS };
    let mut out = panels.len().to_string();
    for &(id, x, y) in panels {
        out += &format!(" {id} {count}");
        for step in 0..count {
            let (s, c) = (step as f32 / STEPS as f32 * std::f32::consts::TAU).sin_cos();
            let (dx, dy) = ((x - 0.5) * 0.8, (y - 0.5) * 0.8);
            let [r, g, b] = spot(px, 0.5 + dx * c - dy * s, 0.5 + dx * s + dy * c, 255);
            out += &format!(" {r} {g} {b} 0 {}", (over.unwrap_or(if step == 0 { 1.5 } else { STEP_SECS }) * 10.0) as u32);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_panel_gets_its_steps_and_the_microphone_none() {
        let layout = json!({"positionData": [{"panelId": 7, "x": 0, "y": 0, "shapeType": 0}, {"panelId": 9, "x": 150, "y": 0, "shapeType": 0}, {"panelId": 3, "x": 75, "y": 0, "shapeType": 1}]});
        let p = panels(&layout);
        assert_eq!(p, [(7, 0.0, 0.5), (9, 1.0, 0.5)]);
        // Red on the left, blue on the right.
        let px: Vec<Px> = (0..64 * 64).map(|i| if i % 64 < 32 { [0.8, 0.1, 0.1] } else { [0.1, 0.1, 0.8] }).collect();
        let text = steps(&p, &px, None);
        let v: Vec<u32> = text.split(' ').map(|n| n.parse().unwrap()).collect();
        assert_eq!(v.len(), 1 + 2 * (2 + STEPS * 5));
        assert_eq!((v[0], v[1], v[2] as usize), (2, 7, STEPS));
        assert!(v[3] > v[5] && v[3 + STEPS * 5 + 2] < v[3 + STEPS * 5 + 4], "{text}");
    }

    #[test]
    fn an_effect_a_white_and_a_colour_come_back() {
        let was = |mode, effect| json!({"colorMode": mode, "effect": effect, "ct": {"value": 3000}, "hue": {"value": 9}, "sat": {"value": 80}, "brightness": {"value": 40}});
        assert_eq!(back(&was("effect", "Forest"))[0].1, json!({"select": "Forest"}));
        assert_eq!(back(&was("ct", "*Solid*"))[0].1, json!({"ct": {"value": 3000}}));
        let solid = back(&was("hs", "*Solid*"));
        assert_eq!(solid[0].1, json!({"hue": {"value": 9}, "sat": {"value": 80}}));
        assert_eq!(solid[1].1, json!({"brightness": {"value": 40}}));
    }

    #[test]
    fn the_name_is_found_in_an_answer() {
        let mut a = question();
        a[2] = 0x84;
        a[7] = 1;
        // One question, one PTR record pointing back at it, its name "Panels 1".
        a.extend_from_slice(&[0xC0, 12, 0, 12, 0, 1, 0, 0, 0, 9, 0, 11, 8]);
        a.extend_from_slice(b"Panels 1");
        a.extend_from_slice(&[0xC0, 12]);
        assert_eq!(name_in(&a).as_deref(), Some("Panels 1"));
        assert_eq!(id_of("Panels 1"), "nanoleaf.Panels1");
        // Cut off anywhere, it's no answer rather than a crash.
        (0..a.len()).for_each(|n| _ = name_in(&a[..n]));
    }
}
