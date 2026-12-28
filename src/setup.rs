//! The window that asks for the way into Home Assistant.

use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use crate::t;

const CLASS: PCWSTR = w!("AeriRoomAmbienceSetup");
const URL: i32 = 10;
const TOKEN: i32 = 11;
/// Who's told that it's connected, and with what.
static MAIN: AtomicIsize = AtomicIsize::new(0);
static MSG: AtomicIsize = AtomicIsize::new(0);

/// Shows the window, or brings it to the front, on a thread of its own.
pub fn open(main: HWND, msg: u32) {
    MAIN.store(main.0 as isize, Relaxed);
    MSG.store(msg as isize, Relaxed);
    std::thread::spawn(|| {
        // SAFETY: the window, its controls and its font are made and used on this thread only.
        unsafe {
            if let Ok(there) = FindWindowW(CLASS, None) {
                let _ = SetForegroundWindow(there);
                return;
            }
            // The controls' present look, which the manifest (build.rs) asks for.
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_STANDARD_CLASSES });
            let Ok(module) = GetModuleHandleW(None) else { return };
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: CLASS, hbrBackground: GetSysColorBrush(COLOR_BTNFACE), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
            let style = WS_CAPTION | WS_SYSMENU;
            let Ok(hwnd) = CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, t(w!("Connect Home Assistant"), w!("Home Assistant verbinden")), style, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(module.into()), None) else { return };
            let k = GetDpiForWindow(hwnd) as i32;
            let px = |v: i32| v * k / 96;
            let mut outer = RECT { left: 0, top: 0, right: px(480), bottom: px(262) };
            let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut outer, style, false, WS_EX_CONTROLPARENT, k as u32);
            let (w, h) = (outer.right - outer.left, outer.bottom - outer.top);
            let _ = SetWindowPos(hwnd, None, (GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2, w, h, SWP_NOZORDER);
            let font = CreateFontW(-px(14), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let add = |class: PCWSTR, text: PCWSTR, style: u32, ex: WINDOW_EX_STYLE, id: i32, (x, y, w, h): (i32, i32, i32, i32)| {
                let made = CreateWindowExW(ex, class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), px(x), px(y), px(w), px(h), Some(hwnd), Some(HMENU(id as isize as _)), Some(module.into()), None);
                if let Ok(c) = made {
                    SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
                }
            };
            let edit = WS_TABSTOP.0 | ES_AUTOHSCROLL as u32;
            let none = WINDOW_EX_STYLE(0);
            add(w!("STATIC"), t(w!("Address"), w!("Adresse")), 0, none, 0, (20, 16, 440, 20));
            add(w!("EDIT"), w!("http://homeassistant.local:8123"), edit, WS_EX_CLIENTEDGE, URL, (20, 38, 440, 26));
            add(w!("STATIC"), t(w!("Long-lived access token"), w!("Langlebiges Zugriffstoken")), 0, none, 0, (20, 78, 440, 20));
            add(w!("EDIT"), w!(""), edit | ES_PASSWORD as u32, WS_EX_CLIENTEDGE, TOKEN, (20, 100, 440, 26));
            let hint = t(
                w!("In Home Assistant: click your name at the bottom left, open \"Security\" and create a token there. It is kept encrypted on this PC and only sent to this address."),
                w!("In Home Assistant: unten links auf deinen Namen, „Sicherheit“ öffnen und dort ein Token erstellen. Es bleibt verschlüsselt auf diesem PC und geht nur an diese Adresse."),
            );
            add(w!("STATIC"), hint, 0, none, 0, (20, 138, 440, 62));
            add(w!("BUTTON"), t(w!("Connect"), w!("Verbinden")), WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32, none, IDOK.0, (250, 214, 100, 30));
            add(w!("BUTTON"), t(w!("Cancel"), w!("Abbrechen")), WS_TABSTOP.0, none, IDCANCEL.0, (360, 214, 100, 30));
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            if let Ok(token) = GetDlgItem(Some(hwnd), TOKEN) {
                let _ = SetFocus(Some(token));
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if !IsDialogMessageW(hwnd, &msg).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let _ = DeleteObject(font.into());
        }
    });
}

fn text(hwnd: HWND, id: i32) -> String {
    let mut buf = [0u16; 2048];
    // SAFETY: the buffer is passed with its size.
    let n = unsafe { GetDlgItemTextW(hwnd, id, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: calls on this thread's own window and controls.
    unsafe {
        match msg {
            WM_COMMAND if wp.0 as i32 == IDOK.0 => {
                let button = GetDlgItem(Some(hwnd), IDOK.0).unwrap_or_default();
                let _ = EnableWindow(button, false);
                let tried = crate::home::connect(&text(hwnd, URL), &text(hwnd, TOKEN));
                let _ = EnableWindow(button, true);
                match tried {
                    Ok(()) => {
                        let _ = PostMessageW(Some(HWND(MAIN.load(Relaxed) as _)), MSG.load(Relaxed) as u32, WPARAM(0), LPARAM(0));
                        let _ = DestroyWindow(hwnd);
                    }
                    Err(e) => {
                        crate::log(&format!("Home Assistant: {e}"));
                        let why = if e.to_string().contains("401") {
                            t(w!("Home Assistant does not accept this token."), w!("Home Assistant nimmt dieses Token nicht an."))
                        } else {
                            t(w!("Home Assistant does not answer at this address. Is it right, and is this PC in the same network?"), w!("Unter dieser Adresse antwortet kein Home Assistant. Stimmt sie, und ist dieser PC im selben Netz?"))
                        };
                        MessageBoxW(Some(hwnd), why, w!("Aeri Room Ambience"), MB_ICONWARNING);
                    }
                }
            }
            WM_COMMAND if wp.0 as i32 == IDCANCEL.0 => _ = DestroyWindow(hwnd),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    LRESULT(0)
}
