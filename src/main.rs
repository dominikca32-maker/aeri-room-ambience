//! The room takes on the colours of the cover Aeri is playing: lamps in Home Assistant,
//! Nanoleaf panels and Magic Home LED controllers.
//!
//! No window, only a symbol beside the clock. One thread waits for Aeri's messages, one talks
//! to the lamps, and this one answers the menu; all of them sleep in between.
#![windows_subsystem = "windows"]

mod aeri;
mod art;
mod colour;
mod home;
mod lamps;
mod magic_home;
mod nanoleaf;
mod net;
mod settings;
mod setup;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use lamps::Want;
use settings::Settings;

const MAIN: PCWSTR = w!("AeriRoomAmbience");
const NAME: PCWSTR = w!("Aeri Room Ambience");
const MSG_AERI: u32 = WM_APP + 1;
const MSG_TRAY: u32 = WM_APP + 2;
const MSG_PAIRED: u32 = WM_APP + 3;
/// A menu entry's number, from `--switch`.
const MSG_SWITCH: u32 = WM_APP + 4;
/// Look for lamps; `wp` 0: Home Assistant was just connected.
const MSG_SEARCH: u32 = WM_APP + 5;
/// The search is over: `wp` lamps were new, `lp` 1 if Home Assistant failed.
const MSG_FOUND: u32 = WM_APP + 6;

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static SEARCHING: AtomicBool = AtomicBool::new(false);

pub fn beside(name: &str) -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(name)
}

pub fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(beside("aeri-room-ambience.log")) {
        // SAFETY: only asks for the time.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let _ = writeln!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {line}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    }
}

/// Everything shown is in German where Windows is, else in English.
pub fn t(en: PCWSTR, de: PCWSTR) -> PCWSTR {
    // SAFETY: only asks for a number; its lower ten bits are the language, 7 is German.
    if unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF == 7 { de } else { en }
}

const LEVELS: [(u8, PCWSTR); 5] = [(100, w!("100 %")), (60, w!("60 %")), (30, w!("30 %")), (15, w!("15 %")), (5, w!("5 %"))];

/// The menu entry a word after `--switch` stands for; a lamp goes by its name or id.
fn entry(word: &str) -> Option<usize> {
    let word = word.to_lowercase();
    Some(match word.as_str() {
        "ambience" => 1,
        "gradient" => 2,
        "all" => 30,
        "brighter" => 31,
        "dimmer" => 32,
        _ => 100 + lamps::list().iter().position(|l| l.name.to_lowercase() == word || l.id.to_lowercase() == word)?,
    })
}

struct App {
    main: HWND,
    icon: HICON,
    set: Settings,
    /// Only there once a lamp follows, or one has to be given its colour back.
    lamps: Option<Sender<Want>>,
    art: art::Art,
    song: bool,
    playing: bool,
}

impl App {
    fn news(&mut self) {
        let mut now = aeri::NOW.lock().unwrap();
        let new = now.new.take();
        (self.song, self.playing) = (now.song, now.playing);
        drop(now);
        if let Some(new) = new {
            self.art = new.cover.map_or_else(art::idle, |c| art::process(&c));
        }
        self.light(false);
    }

    fn light(&mut self, again: bool) {
        if self.lamps.is_none() && self.set.lamps.is_empty() {
            return;
        }
        let want = Want {
            on: self.set.lamps.clone(),
            colour: (self.song && self.set.on).then_some(self.art.accent),
            px: self.set.gradient.then(|| self.art.px.clone()),
            playing: self.playing,
            bright: self.set.brightness,
            again,
            done: None,
        };
        let _ = self.lamps.get_or_insert_with(lamps::start).send(want);
    }

    /// At the end every lamp gets back what it showed; Windows doesn't wait long for that.
    fn lights_back(&mut self) {
        if let Some(lamps) = self.lamps.take() {
            let (tx, rx) = channel();
            let _ = lamps.send(Want { on: Vec::new(), colour: None, px: None, playing: false, bright: 100, again: true, done: Some(tx) });
            let _ = rx.recv_timeout(Duration::from_secs(4));
        }
    }

    /// The symbol beside the clock, with a few words over it if there's something to say.
    fn tray(&self, action: NOTIFY_ICON_MESSAGE, say: Option<&HSTRING>) {
        let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.main, uID: 1, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: MSG_TRAY, hIcon: self.icon, ..Default::default() };
        // SAFETY: a text from this program, ending in 0; the structure has the size it says.
        unsafe {
            data.szTip.iter_mut().zip(NAME.as_wide()).for_each(|(to, c)| *to = *c);
            if let Some(say) = say {
                data.uFlags |= NIF_INFO;
                data.dwInfoFlags = NIIF_NONE;
                data.szInfoTitle.iter_mut().zip(NAME.as_wide()).for_each(|(to, c)| *to = *c);
                data.szInfo.iter_mut().take(255).zip(say.iter()).for_each(|(to, c)| *to = *c);
            }
            let _ = Shell_NotifyIconW(action, &data);
        }
    }

    fn say(&self, en: PCWSTR, de: PCWSTR) {
        // SAFETY: a text from this program.
        let text = t(en, de);
        let text = HSTRING::from_wide(unsafe { text.as_wide() });
        self.tray(NIM_MODIFY, Some(&text));
    }

    fn search(&self) {
        if SEARCHING.swap(true, Relaxed) {
            return;
        }
        let main = self.main.0 as usize;
        std::thread::spawn(move || {
            let (new, wrong) = lamps::search();
            SEARCHING.store(false, Relaxed);
            // SAFETY: posting to a window that may be gone only fails.
            let _ = unsafe { PostMessageW(Some(HWND(main as _)), MSG_FOUND, WPARAM(new), LPARAM(wrong.is_some() as isize)) };
        });
    }

    fn found(&self, new: usize, wrong: bool) {
        if wrong {
            self.say(w!("Home Assistant does not answer. Is it running, and is the token still valid?"), w!("Home Assistant antwortet nicht. Läuft es, und gilt das Token noch?"));
        } else if new > 0 {
            self.say(w!("New lamps found. Switch them on in the menu under \"Lamps\"."), w!("Neue Lampen gefunden. Schalte sie im Menü unter „Lampen“ dazu."));
        } else {
            self.say(w!("No new lamps found."), w!("Keine neuen Lampen gefunden."));
        }
    }

    fn menu(&mut self) {
        let all = lamps::list();
        let tick = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
        // SAFETY: the menu is made, shown and destroyed here.
        let picked = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let _ = AppendMenuW(menu, tick(self.set.on), 1, t(w!("Room ambience"), w!("Raum-Ambiente")));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            if !all.is_empty()
                && let Ok(sub) = CreatePopupMenu()
            {
                for (i, l) in all.iter().enumerate() {
                    // "&" would underline the next letter instead.
                    let _ = AppendMenuW(sub, tick(self.set.lamps.contains(&l.id)), 100 + i, &HSTRING::from(l.name.replace('&', "&&")));
                }
                let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, t(w!("Lamps"), w!("Lampen")));
            }
            let busy = if SEARCHING.load(Relaxed) { MF_GRAYED } else { MF_STRING };
            let _ = AppendMenuW(menu, busy, 3, t(w!("Find lamps"), w!("Lampen suchen")));
            if home::connected() {
                let _ = AppendMenuW(menu, MF_STRING, 5, t(w!("Disconnect Home Assistant"), w!("Home Assistant trennen")));
            } else {
                let _ = AppendMenuW(menu, MF_STRING, 4, t(w!("Connect Home Assistant …"), w!("Home Assistant verbinden …")));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, tick(self.set.gradient), 2, t(w!("Colour gradient instead of one colour"), w!("Farbverlauf statt einer Farbe")));
            if let Ok(level) = CreatePopupMenu() {
                for (i, (v, label)) in LEVELS.iter().enumerate() {
                    let _ = AppendMenuW(level, tick(self.set.brightness == *v), 20 + i, *label);
                }
                let _ = AppendMenuW(menu, MF_POPUP, level.0 as usize, t(w!("Brightness"), w!("Helligkeit")));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, tick(settings::autostart()), 6, t(w!("Start with Windows"), w!("Mit Windows starten")));
            let _ = AppendMenuW(menu, MF_STRING, 7, t(w!("Exit"), w!("Beenden")));
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let _ = SetForegroundWindow(self.main);
            let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, self.main, None);
            let _ = DestroyMenu(menu);
            picked.0
        };
        self.choose(picked as usize);
    }

    /// What the menu entry `picked` does, picked there or from outside.
    fn choose(&mut self, picked: usize) {
        let all = lamps::list();
        match picked {
            1 => self.set.on = !self.set.on,
            2 => self.set.gradient = !self.set.gradient,
            3 => return self.search(),
            4 => return setup::open(self.main, MSG_SEARCH),
            5 => {
                // SAFETY: a question with this program's own text.
                let yes = unsafe { MessageBoxW(Some(self.main), t(w!("Forget the access to Home Assistant? Its lamps no longer follow the music then."), w!("Den Zugang zu Home Assistant vergessen? Dessen Lampen folgen dann nicht mehr der Musik.")), NAME, MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND) };
                if yes != IDYES {
                    return;
                }
                // Its lamps get their light back while there's still a way to them.
                self.set.lamps.retain(|l| !l.starts_with("light."));
                self.lights_back();
                home::forget();
            }
            6 => return settings::set_autostart(!settings::autostart()),
            // SAFETY: ends the loop in `main`.
            7 => return unsafe { PostQuitMessage(0) },
            20..=24 => self.set.brightness = LEVELS[picked - 20].0,
            // All of them on, or if they are, off.
            30 => {
                let on = all.iter().all(|l| self.set.lamps.contains(&l.id));
                self.set.lamps = if on { Vec::new() } else { all.into_iter().map(|l| l.id).collect() };
            }
            31 | 32 => {
                let now = LEVELS.iter().position(|l| l.0 <= self.set.brightness).unwrap_or(LEVELS.len() - 1);
                let to = if picked == 31 { now.saturating_sub(1) } else { (now + 1).min(LEVELS.len() - 1) };
                self.set.brightness = LEVELS[to].0;
            }
            n if n >= 100 && n < 100 + all.len() => {
                let id = &all[n - 100].id;
                if let Some(i) = self.set.lamps.iter().position(|l| l == id) {
                    self.set.lamps.remove(i);
                } else {
                    self.set.lamps.push(id.clone());
                    if id.starts_with("nanoleaf.") && !nanoleaf::paired(id) {
                        pair(self.main, id.clone());
                    }
                }
            }
            _ => return,
        }
        self.light(true);
        self.set.save();
    }
}

/// Asks for the Nanoleaf's button and fetches its key, on a thread of its own.
fn pair(main: HWND, id: String) {
    let main = main.0 as usize;
    std::thread::spawn(move || {
        // SAFETY: a question with this program's own text; posting to a window that may be
        // gone only fails.
        let ask = |text: PCWSTR| unsafe { MessageBoxW(None, text, NAME, MB_OKCANCEL | MB_ICONINFORMATION | MB_SETFOREGROUND) } == IDOK;
        let mut text = t(
            w!("The Nanoleaf needs your permission once.\n\nHold its power button for 5 to 7 seconds until the lights on the controller flash. Then click OK within 30 seconds."),
            w!("Die Nanoleaf braucht einmal deine Erlaubnis.\n\nHalte ihren Einschaltknopf 5 bis 7 Sekunden gedrückt, bis die Lämpchen am Controller blinken. Klick dann innerhalb von 30 Sekunden auf OK."),
        );
        while ask(text) {
            match nanoleaf::pair(&id) {
                Ok(()) => {
                    let _ = unsafe { PostMessageW(Some(HWND(main as _)), MSG_PAIRED, WPARAM(0), LPARAM(0)) };
                    return;
                }
                Err(e) => log(&format!("pairing: {e}")),
            }
            text = t(
                w!("That did not work. Hold the power button for 5 to 7 seconds again until the lights flash, then click OK."),
                w!("Das hat nicht geklappt. Halte den Einschaltknopf noch einmal 5 bis 7 Sekunden, bis die Lämpchen blinken, und klick dann auf OK."),
            );
        }
    });
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: `App` belongs to `main`, which outlives the window's messages. It's only touched
    // on this thread; while a menu or question is open, messages wait in the queue again.
    unsafe {
        let own = matches!(msg, MSG_AERI..=MSG_FOUND) || (msg != 0 && msg == TASKBAR_CREATED.load(Relaxed));
        match msg {
            WM_CLOSE => PostQuitMessage(0),
            WM_ENDSESSION if wp.0 != 0 => PostQuitMessage(0),
            // Sent, or handed on by a menu's or question's own loop: for `main`'s loop to take.
            _ if own => _ = PostThreadMessageW(windows::Win32::System::Threading::GetCurrentThreadId(), msg, wp, lp),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    LRESULT(0)
}

/// A glowing lamp, drawn rather than shipped as a file.
fn icon() -> HICON {
    const N: usize = 32;
    let mut px = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 12.5);
            let r = (dx * dx + dy * dy).sqrt();
            let bulb = (12.0 - r).clamp(0.0, 1.0);
            let base = (10..=21).contains(&x) && ((25..=26).contains(&y) || (29..=30).contains(&y) && (12..=19).contains(&x));
            // Around the bulb from violet to orange.
            let k = (dx + dy + 17.0) / 34.0;
            let c = if base { [200.0; 3] } else { [240.0 - 180.0 * k, 90.0 + 80.0 * k, 170.0 + 85.0 * k] };
            let a = if base { 1.0 } else { bulb };
            px[(y * N + x) * 4..][..4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, (a * 255.0) as u8]);
        }
    }
    // SAFETY: a mask of 1 and a picture of 32 bits a pixel, as passed.
    unsafe { CreateIcon(None, N as i32, N as i32, 1, 32, [0u8; N * N / 8].as_ptr(), px.as_ptr()) }.unwrap_or_default()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // SAFETY: start-up calls on the main thread; every pointer passed lives for its call, the
    // class and the window until the end.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if let Some(i) = args.iter().position(|a| a == "--switch") {
            // 1: not running, 2: no such thing to switch.
            let Some(entry) = args.get(i + 1).and_then(|w| entry(w)) else { std::process::exit(2) };
            let Ok(h) = FindWindowW(MAIN, None) else { std::process::exit(1) };
            return PostMessageW(Some(h), MSG_SWITCH, WPARAM(entry), LPARAM(0));
        }
        if args.iter().any(|a| a == "--exit") {
            if let Ok(h) = FindWindowW(MAIN, None) {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
        let _only = CreateMutexW(None, true, w!("Local\\AeriRoomAmbience"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = std::fs::remove_file(beside("aeri-room-ambience.log"));
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(main_proc), hInstance: module, lpszClassName: MAIN, ..Default::default() });
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let main = CreateWindowExW(WS_EX_TOOLWINDOW, MAIN, NAME, WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
        let first = !Settings::exists();
        let mut app = App { main, icon: icon(), set: Settings::load(), lamps: None, art: art::idle(), song: false, playing: false };
        app.tray(NIM_ADD, None);
        if first {
            app.set.save();
            app.say(w!("Running. Click this symbol and choose \"Find lamps\"."), w!("Läuft. Klick auf dieses Symbol und wähle „Lampen suchen“."));
        }
        if beside(lamps::BEFORE).exists() {
            // Ended without giving the lamps back last time.
            app.lamps = Some(lamps::start());
            app.light(true);
        }
        aeri::start(main, MSG_AERI);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            // What `main_proc` handed on has no window.
            if !msg.hwnd.0.is_null() {
                DispatchMessageW(&msg);
                continue;
            }
            match msg.message {
                MSG_AERI => app.news(),
                MSG_PAIRED => app.light(true),
                MSG_SWITCH => app.choose(msg.wParam.0),
                MSG_SEARCH => app.search(),
                MSG_FOUND => app.found(msg.wParam.0, msg.lParam.0 != 0),
                MSG_TRAY if matches!(msg.lParam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => app.menu(),
                m if m == TASKBAR_CREATED.load(Relaxed) => app.tray(NIM_ADD, None),
                _ => {}
            }
        }
        app.tray(NIM_DELETE, None);
        app.lights_back();
        Ok(())
    }
}
