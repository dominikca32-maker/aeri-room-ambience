//! The choices from the tray menu, in a small text file beside the program.

use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, w};

const FILE: &str = "aeri-room-ambience.ini";

pub struct Settings {
    pub on: bool,
    /// The lamps that follow, by their ids in lamps.txt.
    pub lamps: Vec<String>,
    /// The cover's colours on them rather than one.
    pub gradient: bool,
    /// In percent of what each lamp had before.
    pub brightness: u8,
}

impl Settings {
    pub fn load() -> Self {
        Self::read(&std::fs::read_to_string(crate::beside(FILE)).unwrap_or_default())
    }

    pub fn exists() -> bool {
        crate::beside(FILE).exists()
    }

    fn read(text: &str) -> Self {
        let get = |key: &str| text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim());
        let on = |key, usual| match get(key) {
            Some("0") => false,
            Some("1") => true,
            _ => usual,
        };
        Self {
            on: on("on", true),
            lamps: get("lamps").unwrap_or_default().split(',').map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect(),
            gradient: on("gradient", true),
            brightness: get("brightness").and_then(|v| v.parse::<u8>().ok()).unwrap_or(60).clamp(1, 100),
        }
    }

    fn text(&self) -> String {
        format!("on={}\r\nlamps={}\r\ngradient={}\r\nbrightness={}\r\n", self.on as u8, self.lamps.join(","), self.gradient as u8, self.brightness)
    }

    pub fn save(&self) {
        if let Err(e) = std::fs::write(crate::beside(FILE), self.text()) {
            crate::log(&format!("settings: {e}"));
        }
    }
}

const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: windows::core::PCWSTR = w!("AeriRoomAmbience");

pub fn autostart() -> bool {
    // SAFETY: only asks whether the value is there.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn set_autostart(on: bool) {
    // SAFETY: the string outlives the call, passed with its size including the end.
    let done = unsafe {
        if on {
            let line = HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(line.as_ptr() as _), (line.len() as u32 + 1) * 2)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if let Err(e) = done.ok() {
        crate::log(&format!("autostart: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn choices_come_back_and_nonsense_is_ignored() {
        let mut s = Settings::read("on=x\nnonsense\nbrightness=900");
        assert!(s.on && s.gradient && s.brightness == 60 && s.lamps.is_empty());
        (s.gradient, s.brightness) = (false, 15);
        s.lamps = vec!["light.a".into(), "magichome.B".into()];
        let s = Settings::read(&s.text());
        assert_eq!(s.lamps, ["light.a", "magichome.B"]);
        assert!(!s.gradient && s.brightness == 15);
    }
}
