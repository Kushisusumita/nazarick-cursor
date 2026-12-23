//! Thin wrappers over the Windows API: layered windows, tray icon, raw wheel input, settings.
use std::{cell::RefCell, ffi::c_void, mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
    UI::{HiDpi::*, Input::{KeyboardAndMouse::GetAsyncKeyState, *}, Shell::*, WindowsAndMessaging::*},
};

/// Interface text: Russian on a Russian Windows, English everywhere else.
pub fn t(english: &'static str, russian: &'static str) -> &'static str {
    if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 0x19 { russian } else { english }
}
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub fn make_dpi_aware() { unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); } }
pub fn message(text: &str, warning: bool) {
    let style = MB_OK | if warning { MB_ICONWARNING } else { 0 };
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(t("Nazarick", "Назарик")).as_ptr(), style); }
}
pub struct Instance(HANDLE);
impl Drop for Instance { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
pub fn single_instance(name: &str) -> Option<Instance> {
    unsafe {
        let handle = CreateMutexW(null(), 1, wide(name).as_ptr());
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        let instance = Instance(handle);
        (!handle.is_null() && !taken).then_some(instance)
    }
}

// ---------------------------------------------------------------- pointer and buttons

/// Position of the pointer, or None while it is hidden or suppressed.
pub fn pointer() -> Option<(i32, i32)> {
    unsafe {
        let mut info: CURSORINFO = zeroed();
        info.cbSize = size_of::<CURSORINFO>() as u32;
        (GetCursorInfo(&mut info) != 0 && info.flags & 3 == CURSOR_SHOWING).then_some((info.ptScreenPos.x, info.ptScreenPos.y))
    }
}
/// Primary, secondary and middle button, honouring swapped buttons.
pub fn buttons() -> [bool; 3] {
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let keys = if swapped { [2, 1, 4] } else { [1, 2, 4] };
        keys.map(|k| GetAsyncKeyState(k) < 0)
    }
}
pub fn double_click_seconds() -> f64 {
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() as f64 / 1000.0 }
}
pub struct Metrics { pub dpi: u32, pub drag: (i32, i32), pub double: (i32, i32) }
pub fn monitor_at(p: (i32, i32)) -> isize { unsafe { MonitorFromPoint(POINT { x: p.0, y: p.1 }, MONITOR_DEFAULTTONEAREST) as isize } }
pub fn metrics(monitor: isize) -> Metrics {
    unsafe {
        let (mut x, mut y) = (0, 0);
        let dpi = if GetDpiForMonitor(monitor as _, MDT_EFFECTIVE_DPI, &mut x, &mut y) != 0 || x < 48 { 96 } else { x };
        let m = |i| GetSystemMetricsForDpi(i, dpi);
        Metrics {
            dpi,
            drag: (m(SM_CXDRAG).max(2), m(SM_CYDRAG).max(2)),
            double: ((m(SM_CXDOUBLECLK) / 2).max(2), (m(SM_CYDOUBLECLK) / 2).max(2)),
        }
    }
}
pub fn refresh_rate() -> f64 {
    unsafe {
        let dc = GetDC(null_mut());
        let hz = GetDeviceCaps(dc, VREFRESH as i32);
        ReleaseDC(null_mut(), dc);
        if hz < 30 { 60.0 } else { hz as f64 }
    }
}

// ---------------------------------------------------------------- layered windows

fn class(name: &str, proc: WNDPROC) -> Vec<u16> {
    let name = wide(name);
    unsafe {
        let mut c: WNDCLASSW = zeroed();
        c.lpfnWndProc = proc;
        c.hInstance = GetModuleHandleW(null());
        c.lpszClassName = name.as_ptr();
        RegisterClassW(&c); // A repeated registration fails harmlessly.
    }
    name
}
unsafe extern "system" fn layer_proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_DPICHANGED => 0, // Already sized in physical pixels
        _ => DefWindowProcW(w, m, a, b),
    }
}

/// Click-through topmost window that owns a small reusable 32-bit surface.
pub struct Layer { window: HWND, dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, bits: *mut u8, width: usize, height: usize, showing: bool }
impl Layer {
    pub fn new() -> Layer {
        let name = class("NazarickFX.Layer", Some(layer_proc));
        let ex = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_TOPMOST;
        let window = unsafe {
            CreateWindowExW(ex, name.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), GetModuleHandleW(null()), null())
        };
        Layer { window, dc: null_mut(), bitmap: null_mut(), old: null_mut(), bits: null_mut(), width: 0, height: 0, showing: false }
    }
    /// Premultiplied BGRA surface of at least `w` x `h`, returned with its real size.
    pub fn surface(&mut self, w: usize, h: usize, exact: bool) -> Option<(&mut [u8], usize, usize)> {
        if self.bits.is_null() || w > self.width || h > self.height || (exact && (w, h) != (self.width, self.height)) {
            let (w, h) = if exact { (w, h) } else { (self.width.max((w + 63) & !63), self.height.max((h + 63) & !63)) };
            self.free();
            unsafe {
                self.dc = CreateCompatibleDC(null_mut());
                let mut info: BITMAPINFO = zeroed();
                info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w as i32;
                info.bmiHeader.biHeight = -(h as i32);
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                let mut bits: *mut c_void = null_mut();
                self.bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if self.dc.is_null() || self.bitmap.is_null() || bits.is_null() { self.free(); return None; }
                self.old = SelectObject(self.dc, self.bitmap as HGDIOBJ);
                (self.bits, self.width, self.height) = (bits as *mut u8, w, h);
            }
        }
        let all = unsafe { std::slice::from_raw_parts_mut(self.bits, self.width * self.height * 4) };
        if !exact { all.fill(0); }
        Some((all, self.width, self.height))
    }
    pub fn present(&mut self, x: i32, y: i32, w: usize, h: usize) {
        unsafe {
            GdiFlush();
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let (at, size, from) = (POINT { x, y }, SIZE { cx: w as i32, cy: h as i32 }, POINT { x: 0, y: 0 });
            if UpdateLayeredWindow(self.window, null_mut(), &at, &size, self.dc, &from, 0, &blend, ULW_ALPHA) == 0 { self.hide(); return; }
            if !self.showing {
                self.showing = SetWindowPos(self.window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW) != 0;
            }
        }
    }
    pub fn hide(&mut self) { if self.showing { unsafe { ShowWindow(self.window, SW_HIDE); } self.showing = false; } }
    fn free(&mut self) {
        unsafe {
            if !self.old.is_null() { SelectObject(self.dc, self.old); }
            if !self.bitmap.is_null() { DeleteObject(self.bitmap as HGDIOBJ); }
            if !self.dc.is_null() { DeleteDC(self.dc); }
        }
        (self.old, self.bitmap, self.dc, self.bits, self.width, self.height) = (null_mut(), null_mut(), null_mut(), null_mut(), 0, 0);
    }
}
impl Drop for Layer { fn drop(&mut self) { self.hide(); self.free(); unsafe { DestroyWindow(self.window); } } }

// ---------------------------------------------------------------- hidden window: tray and wheel

pub enum Event { Wheel(i32), Toggle, Menu, Restore, Quit }
thread_local! { static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) }; static RESTART: RefCell<u32> = const { RefCell::new(0) }; }
fn push(e: Event) { EVENTS.with(|q| q.borrow_mut().push(e)); }
pub fn events() -> Vec<Event> { EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut())) }
const TRAY: u32 = WM_APP + 1;

unsafe extern "system" fn host_proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        WM_INPUT => {
            let mut data: RAWINPUT = zeroed();
            let mut size = size_of::<RAWINPUT>() as u32;
            let read = GetRawInputData(b as HRAWINPUT, RID_INPUT, &mut data as *mut _ as *mut c_void, &mut size, size_of::<RAWINPUTHEADER>() as u32);
            if read != u32::MAX && read > 0 && data.header.dwType == RIM_TYPEMOUSE {
                let wheel = data.data.mouse.Anonymous.Anonymous;
                let delta = wheel.usButtonData as i16;
                if wheel.usButtonFlags as u32 & 0x0400 != 0 && delta != 0 { push(Event::Wheel(if delta > 0 { -1 } else { 1 })); }
            }
        }
        TRAY => match b as u32 {
            WM_LBUTTONUP => push(Event::Toggle),
            WM_RBUTTONUP => push(Event::Menu),
            _ => {}
        },
        WM_CLOSE => { push(Event::Quit); return 0; }
        WM_ENDSESSION if a != 0 => push(Event::Quit),
        _ if m != 0 && RESTART.with(|r| *r.borrow() == m) => push(Event::Restore),
        _ => {}
    }
    DefWindowProcW(w, m, a, b)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Item { Title(&'static str), Line, Check(u32, &'static str, bool, bool), Radio(u32, &'static str, bool), Plain(u32, &'static str) }

pub struct Host { window: HWND, icon: HICON, visible: bool, listening: bool }
impl Host {
    pub fn new() -> Host {
        unsafe {
            let name = class("NazarickFX.Host", Some(host_proc));
            RESTART.with(|r| *r.borrow_mut() = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            let module = GetModuleHandleW(null());
            let window = CreateWindowExW(WS_EX_TOOLWINDOW, name.as_ptr(), wide("NazarickFX").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), module, null());
            let (w, h) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            let mut icon = LoadImageW(module, 1 as *const u16, IMAGE_ICON, w, h, 0) as HICON;
            if icon.is_null() { icon = LoadIconW(null_mut(), IDI_APPLICATION); }
            Host { window, icon, visible: false, listening: false }
        }
    }
    pub fn tray(&mut self, tip: &str, again: bool) {
        unsafe {
            let mut data: NOTIFYICONDATAW = zeroed();
            data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = self.window;
            data.uID = 1;
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            data.uCallbackMessage = TRAY;
            data.hIcon = self.icon;
            for (to, from) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) { *to = from; }
            if self.visible && !again { Shell_NotifyIconW(NIM_MODIFY, &data); } else { self.visible = Shell_NotifyIconW(NIM_ADD, &data) != 0; }
        }
    }
    /// A mouse-only registration; it neither captures nor redirects normal input.
    pub fn listen(&mut self, enabled: bool) {
        if enabled == self.listening { return; }
        let device = RAWINPUTDEVICE {
            usUsagePage: 1, usUsage: 2, dwFlags: if enabled { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if enabled { self.window } else { null_mut() },
        };
        self.listening = unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } != 0 && enabled;
    }
    /// Shows the menu at the pointer and returns the chosen command, 0 for none.
    pub fn menu(&self, items: &[Item], sub: (&str, &[Item])) -> u32 {
        unsafe {
            let (menu, inner) = (CreatePopupMenu(), CreatePopupMenu());
            let add = |to: HMENU, item: Item| {
                let (flags, id, text) = match item {
                    Item::Title(t) => (MF_STRING | MF_GRAYED, 0, t),
                    Item::Line => (MF_SEPARATOR, 0, ""),
                    Item::Check(id, t, on, enabled) => (MF_STRING | if on { MF_CHECKED } else { 0 } | if enabled { 0 } else { MF_GRAYED }, id, t),
                    Item::Radio(id, t, on) => (MF_STRING | if on { MF_CHECKED } else { 0 }, id, t),
                    Item::Plain(id, t) => (MF_STRING, id, t),
                };
                AppendMenuW(to, flags, id as usize, wide(text).as_ptr());
                if let Item::Radio(id, _, true) = item { CheckMenuRadioItem(to, id, id, id, MF_BYCOMMAND); }
            };
            for &i in sub.1 { add(inner, i); }
            for (n, &i) in items.iter().enumerate() {
                if n + 2 == items.len() { AppendMenuW(menu, MF_POPUP, inner as usize, wide(sub.0).as_ptr()); }
                add(menu, i);
            }
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            SetForegroundWindow(self.window);
            let chosen = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, self.window, null());
            PostMessageW(self.window, WM_NULL, 0, 0);
            DestroyMenu(menu); // Also destroys the submenu.
            chosen as u32
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.listen(false);
        unsafe {
            if self.visible {
                let mut data: NOTIFYICONDATAW = zeroed();
                data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
                data.hWnd = self.window;
                data.uID = 1;
                Shell_NotifyIconW(NIM_DELETE, &data);
            }
            DestroyWindow(self.window);
        }
    }
}

// ---------------------------------------------------------------- message loop

pub struct Pacer { timer: HANDLE, armed: bool }
impl Pacer {
    pub fn new() -> Pacer {
        unsafe {
            let mut timer = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
            if timer.is_null() { timer = CreateWaitableTimerExW(null(), null(), 0, TIMER_ALL_ACCESS); }
            Pacer { timer, armed: false }
        }
    }
    /// Dispatches messages until the next tick (Some(true)), an event (Some(false)) or WM_QUIT (None).
    pub fn wait(&mut self, seconds: Option<f64>) -> Option<bool> {
        unsafe {
            match seconds {
                Some(s) if !self.armed => { let due = -(s * 1e7) as i64; self.armed = SetWaitableTimer(self.timer, &due, 0, None, null(), 0) != 0; }
                None if self.armed => { CancelWaitableTimer(self.timer); self.armed = false; }
                _ => {}
            }
            let tick = MsgWaitForMultipleObjectsEx(1, &self.timer, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_OBJECT_0;
            if tick { self.armed = false; }
            let mut m: MSG = zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.message == WM_QUIT { return None; }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            Some(tick && seconds.is_some())
        }
    }
}
impl Drop for Pacer { fn drop(&mut self) { unsafe { CloseHandle(self.timer); } } }

// ---------------------------------------------------------------- settings

pub fn read_dword(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut value as *mut _ as *mut c_void, &mut size) };
    (ok == ERROR_SUCCESS).then_some(value)
}
pub fn write_dword(key: &str, name: &str, value: u32) {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_DWORD, &value as *const _ as *const c_void, 4); }
}
pub fn write_text(key: &str, name: &str, value: &str) {
    let data = wide(value);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), REG_SZ, data.as_ptr() as *const c_void, data.len() as u32 * 2); }
}
/// Raw data and type, so that literal environment variables survive a round trip.
fn read_raw(key: &str, name: &str) -> Option<(u32, Vec<u8>)> {
    let (key, name) = (wide(key), wide(name));
    let (mut kind, mut size) = (0u32, 0u32);
    unsafe {
        let flags = RRF_RT_ANY | RRF_NOEXPAND;
        if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), flags, &mut kind, null_mut(), &mut size) != ERROR_SUCCESS { return None; }
        let mut data = vec![0u8; size as usize];
        if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), flags, &mut kind, data.as_mut_ptr() as *mut c_void, &mut size) != ERROR_SUCCESS { return None; }
        data.truncate(size as usize);
        Some((kind, data))
    }
}
pub fn read_text(key: &str, name: &str) -> Option<String> {
    let (kind, data) = read_raw(key, name)?;
    if kind != REG_SZ && kind != REG_EXPAND_SZ { return None; }
    let units: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&units))
}
/// Copies one value between keys. Returns false when the source does not have it.
pub fn copy_value(from: &str, to: &str, name: &str) -> bool {
    let Some((kind, data)) = read_raw(from, name) else { return false };
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, wide(to).as_ptr(), wide(name).as_ptr(), kind, data.as_ptr() as *const c_void, data.len() as u32) == ERROR_SUCCESS }
}
pub fn delete_value(key: &str, name: &str) { unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr()); } }
pub fn delete_tree(key: &str) { unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()); } }

pub fn cursor_loads(file: &std::path::Path) -> bool {
    unsafe {
        let cursor = LoadImageW(null_mut(), wide(&file.to_string_lossy()).as_ptr(), IMAGE_CURSOR, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE);
        if !cursor.is_null() { DestroyCursor(cursor as HCURSOR); }
        !cursor.is_null()
    }
}
pub fn reload_cursors() -> bool { unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0) != 0 } }
/// Asks a running copy to exit and waits until it is gone.
pub fn close_running() {
    let name = wide("NazarickFX.Host");
    for i in 0..40 {
        let window = unsafe { FindWindowW(name.as_ptr(), null()) };
        if window.is_null() { return; }
        if i % 10 == 0 { unsafe { PostMessageW(window, WM_CLOSE, 0, 0); } }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
pub fn load_options() -> Option<u32> { read_dword("Software\\NazarickFX", "Options") }
pub fn save_options(value: u32) { write_dword("Software\\NazarickFX", "Options", value); }

/// Same size setting as Settings > Accessibility > Mouse pointer. Windows picks the closest
/// drawing from each ANI file and remembers the choice for the current user.
pub fn pointer_size() -> u32 { read_dword("Control Panel\\Cursors", "CursorBaseSize").unwrap_or(32) }
pub fn set_pointer_size(size: u32) -> bool {
    if unsafe { SystemParametersInfoW(0x2029, 0, size as usize as *mut c_void, SPIF_UPDATEINIFILE) } == 0 { return false; }
    // Keeps the slider in Settings (1 = 32 px, 16 px per step) in agreement.
    write_dword("Software\\Microsoft\\Accessibility", "CursorSize", (size - 32) / 16 + 1);
    true
}
