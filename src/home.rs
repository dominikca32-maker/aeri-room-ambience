//! Lamps through Home Assistant, by its REST interface.

use std::io::{Error, Result};

use serde_json::{Value, json};

use crate::colour::hs;
use crate::lamps::Lamp;
use crate::{art::Px, net};

const KEY: &str = "home-assistant.dat";

pub struct Home {
    url: String,
    /// Only ever sent to `url`; on disk it's sealed for this Windows user.
    token: String,
}

pub fn connected() -> bool {
    crate::beside(KEY).exists()
}

pub fn forget() {
    let _ = std::fs::remove_file(crate::beside(KEY));
}

/// Tries an address and a token, and keeps them when Home Assistant takes them.
pub fn connect(url: &str, token: &str) -> Result<()> {
    let url = url.trim().trim_end_matches('/');
    let url = if url.contains("://") { url.to_owned() } else { format!("http://{url}") };
    let home = Home { url, token: token.trim().to_owned() };
    if home.token.is_empty() || home.token.contains(char::is_whitespace) {
        return Err(Error::other("401"));
    }
    home.ask("/api/", None)?;
    net::seal(KEY, &json!({ "url": home.url, "token": home.token }))
}

impl Home {
    pub fn open() -> Result<Self> {
        let kept = net::unseal(KEY)?;
        let text = |key: &str| kept[key].as_str().unwrap_or_default().to_owned();
        Ok(Self { url: text("url"), token: text("token") })
    }

    fn ask(&self, path: &str, body: Option<&Value>) -> Result<Value> {
        let headers = format!("Authorization: Bearer {}\r\nContent-Type: application/json\r\n", self.token);
        let body = body.map(|b| b.to_string());
        let (status, answer) = net::send(if body.is_some() { "POST" } else { "GET" }, &format!("{}{path}", self.url), Some(&headers), body.as_deref().map(str::as_bytes))?;
        if status == 200 { Ok(serde_json::from_slice(&answer)?) } else { Err(Error::other(format!("Home Assistant answers {status}"))) }
    }

    /// Every light that can show colours.
    pub fn lamps(&self) -> Result<Vec<Lamp>> {
        Ok(lights(&self.ask("/api/states", None)?))
    }

    /// What it shows now; `None` when it's off.
    pub fn state(&self, id: &str) -> Result<Option<Value>> {
        let now = self.ask(&format!("/api/states/{id}"), None)?;
        Ok((now["state"] == "on").then(|| now["attributes"].clone()))
    }

    pub fn show(&self, id: &str, colour: Px, was: &Value, percent: u8, seconds: f32) -> Result<()> {
        let bright = (was["brightness"].as_f64().unwrap_or(255.0) / 255.0 * percent as f64).round().max(1.0);
        self.turn_on(&json!({ "entity_id": id, "hs_color": hs(colour), "brightness_pct": bright, "transition": seconds }))
    }

    pub fn give_back(&self, id: &str, was: &Value) -> Result<()> {
        self.turn_on(&back(id, was))
    }

    fn turn_on(&self, call: &Value) -> Result<()> {
        self.ask("/api/services/light/turn_on", Some(call)).map(drop)
    }
}

fn lights(states: &Value) -> Vec<Lamp> {
    let coloured = |s: &Value| s["attributes"]["supported_color_modes"].as_array().is_some_and(|m| m.iter().any(|m| matches!(m.as_str(), Some("hs" | "xy" | "rgb" | "rgbw" | "rgbww"))));
    let lamp = |s: &Value| {
        let id = s["entity_id"].as_str().filter(|id| id.starts_with("light."))?;
        Some(Lamp { id: id.to_owned(), name: s["attributes"]["friendly_name"].as_str().unwrap_or(id).to_owned() })
    };
    states.as_array().into_iter().flatten().filter(|s| coloured(s)).filter_map(lamp).collect()
}

/// The call that brings back a light's effect or colour, and its brightness.
fn back(id: &str, was: &Value) -> Value {
    let mut call = json!({ "entity_id": id });
    let mode = was["color_mode"].as_str().unwrap_or_default();
    let effect = was["effect"].as_str().is_some_and(|e| !e.is_empty() && !e.eq_ignore_ascii_case("off") && !e.eq_ignore_ascii_case("none") && !e.starts_with('*'));
    let what = if effect { "effect" } else if mode == "color_temp" { "color_temp_kelvin" } else { "hs_color" };
    for key in [what, "brightness"] {
        if !was[key].is_null() {
            call[key] = was[key].clone();
        }
    }
    call
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_gets_its_effect_or_colour_back() {
        let was = json!({"effect": "Fire", "brightness": 90, "color_mode": "hs", "hs_color": [1, 2]});
        assert_eq!(back("light.x", &was), json!({"entity_id": "light.x", "effect": "Fire", "brightness": 90}));
        let was = json!({"effect": null, "brightness": 90, "color_mode": "color_temp", "color_temp_kelvin": 3000, "hs_color": [1, 2]});
        assert_eq!(back("light.x", &was), json!({"entity_id": "light.x", "color_temp_kelvin": 3000, "brightness": 90}));
    }

    #[test]
    fn only_lights_with_colours_are_offered() {
        let l = lights(&json!([
            {"entity_id": "light.a", "attributes": {"friendly_name": "A", "supported_color_modes": ["color_temp", "hs"]}},
            {"entity_id": "light.b", "attributes": {"supported_color_modes": ["brightness"]}},
            {"entity_id": "switch.c", "attributes": {"supported_color_modes": ["hs"]}}
        ]));
        assert_eq!(l.iter().map(|l| (l.id.as_str(), l.name.as_str())).collect::<Vec<_>>(), [("light.a", "A")]);
    }
}
