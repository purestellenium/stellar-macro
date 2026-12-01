//! The few Windows calls fishing needs: find Roblox's window, read pixels
//! from the screen, move and click the mouse, and press keys.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, HDC, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, MOD_NOREPEAT, RegisterHotKey,
    UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetCursorPos, GetWindowRect, GetForegroundWindow, GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY,
    WM_QUIT, GetSystemMetrics, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, BringWindowToTop, SetForegroundWindow, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN,
};

/// Roblox's game window: its handle and client area on screen, in real pixels.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub hwnd: HWND,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

unsafe impl Send for Window {}

fn roblox_pids() -> Vec<u32> {
    let mut pids = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return pids;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_ascii_lowercase();
            if name == "robloxplayerbeta.exe" || name == "windows10universal.exe" {
                pids.push(e.th32ProcessID);
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    pids
}

struct Search {
    pids: Vec<u32>,
    best: Option<Window>,
}

unsafe extern "system" fn each_window(hwnd: HWND, data: LPARAM) -> i32 {
    unsafe {
        let s = &mut *(data as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if s.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
            if let Some(w) = client(hwnd)
                && w.w * w.h > s.best.map_or(0, |b| b.w * b.h)
            {
                s.best = Some(w);
            }
        }
    }
    1
}

fn client(hwnd: HWND) -> Option<Window> {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mut p = POINT { x: 0, y: 0 };
        if GetClientRect(hwnd, &mut r) == 0 || ClientToScreen(hwnd, &mut p) == 0 {
            return None;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        (w > 200 && h > 150).then_some(Window { hwnd, x: p.x, y: p.y, w, h })
    }
}

/// The biggest visible Roblox window, or None.
pub fn roblox() -> Option<Window> {
    let mut s = Search { pids: roblox_pids(), best: None };
    if s.pids.is_empty() {
        return None;
    }
    unsafe { EnumWindows(Some(each_window), &mut s as *mut Search as LPARAM) };
    s.best
}

impl Window {
    /// The same window, re-measured (it may have moved or resized).
    pub fn refresh(&self) -> Option<Window> {
        client(self.hwnd)
    }

    pub fn in_front(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd }
    }

    /// Bring Roblox to the front. False if Windows won't.
    pub fn focus(&self) -> bool {
        bring_to_front(self.hwnd)
    }

    /// Windows' display scale for the window (1.25 at 125%). Roblox's top bar grows with it;
    /// the game's own interface scales with the window size instead.
    pub fn dpi_scale(&self) -> f64 {
        let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(self.hwnd) };
        if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 }
    }
}

/// The window in front now (to give it back after a quick job in Roblox).
pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Put a window back in front (after a quick job in Roblox). False if it's gone or
/// Windows won't.
pub fn set_foreground(hwnd: HWND) -> bool {
    !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 && bring_to_front(hwnd)
}

/// Bring a window to the front, a few tries. Windows often refuses a plain
/// SetForegroundWindow from a background app (it flashes the taskbar button instead), but
/// allows it while this thread shares input with the window in front now.
fn bring_to_front(hwnd: HWND) -> bool {
    for _ in 0..5 {
        unsafe {
            let front = GetForegroundWindow();
            if front == hwnd {
                return true;
            }
            let me = GetCurrentThreadId();
            let theirs = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, std::ptr::null_mut()) };
            let attached = theirs != 0 && theirs != me && AttachThreadInput(me, theirs, 1) != 0;
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            if attached {
                AttachThreadInput(me, theirs, 0);
            }
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    unsafe { GetForegroundWindow() == hwnd }
}

/// A screenshot of part of the screen, as RGB.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 3]>,
}

impl Img {
    pub fn at(&self, x: usize, y: usize) -> [u8; 3] {
        self.px[y * self.w + x]
    }
}

/// Grab a screen rectangle (left, top, right, bottom). None if it's empty or the copy failed.
pub fn grab(l: i32, t: i32, r: i32, b: i32) -> Option<Img> {
    let (w, h) = (r - l, b - t);
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let out = copy_into(screen, w, h, |mem| BitBlt(mem, 0, 0, w, h, screen, l, t, SRCCOPY) != 0);
        ReleaseDC(std::ptr::null_mut(), screen);
        out
    }
}

/// Make a `w`x`h` bitmap like `like`, let `draw` paint it, and read it back as RGB.
unsafe fn copy_into(like: HDC, w: i32, h: i32, draw: impl FnOnce(HDC) -> bool) -> Option<Img> {
    unsafe {
        let mem = CreateCompatibleDC(like);
        let bmp = CreateCompatibleBitmap(like, w, h);
        let old = SelectObject(mem, bmp);
        let copied = draw(mem);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut raw = vec![0u8; (w * h * 4) as usize];
        let rows = if copied {
            GetDIBits(mem, bmp, 0, h as u32, raw.as_mut_ptr() as *mut c_void, &mut info, DIB_RGB_COLORS)
        } else {
            0
        };
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        if rows != h {
            return None;
        }
        let px = raw.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect(); // BGRA -> RGB
        Some(Img { w: w as usize, h: h as usize, px })
    }
}

/// Roblox's game area as it looks now. In front, it's copied off the screen; behind other
/// windows, Roblox is asked to draw itself (PrintWindow). None if that came out blank.
pub fn capture(win: &Window) -> Option<Img> {
    let win = win.refresh()?;
    let img = if win.in_front() { grab(win.x, win.y, win.x + win.w, win.y + win.h) } else { print_window(&win) }?;
    let lit = img.px.iter().step_by(97).any(|p| p.iter().any(|&c| c > 24));
    lit.then_some(img)
}

fn print_window(win: &Window) -> Option<Img> {
    const PW_RENDERFULLCONTENT: u32 = 2; // also draws GPU-rendered windows
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(win.hwnd, &mut r) == 0 {
            return None;
        }
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(std::ptr::null_mut());
        let whole = copy_into(screen, ww, wh, |mem| PrintWindow(win.hwnd, mem, PW_RENDERFULLCONTENT) != 0);
        ReleaseDC(std::ptr::null_mut(), screen);
        let whole = whole?;
        // cut the game (client area) out of the whole window (title bar, borders)
        let (dx, dy) = ((win.x - r.left).max(0) as usize, (win.y - r.top).max(0) as usize);
        let (w, h) = ((win.w as usize).min(whole.w.saturating_sub(dx)), (win.h as usize).min(whole.h.saturating_sub(dy)));
        if w == 0 || h == 0 {
            return None;
        }
        let px = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| whole.at(dx + x, dy + y)).collect();
        Some(Img { w, h, px })
    }
}

/// A screenshot as a JPEG for Discord, no wider than 1600 px.
pub fn jpeg(img: &Img) -> Option<Vec<u8>> {
    const MAX_W: u32 = 1600;
    let (w, h) = (img.w as u32, img.h as u32);
    let mut rgb = image::RgbImage::from_fn(w, h, |x, y| image::Rgb(img.at(x as usize, y as usize)));
    if w > MAX_W {
        let nh = (h as u64 * MAX_W as u64 / w as u64).max(1) as u32;
        rgb = image::imageops::resize(&rgb, MAX_W, nh, image::imageops::FilterType::Triangle);
    }
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&rgb).ok()?;
    Some(out)
}

/// Roblox's game area as a JPEG, if Roblox is open and drew something.
pub fn roblox_jpeg() -> Option<Vec<u8>> {
    jpeg(&capture(&roblox()?)?)
}

fn send(input: INPUT) -> bool {
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}

fn mouse(flags: u32, dx: i32, dy: i32) -> bool {
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    })
}

/// Screen pixel to SendInput's 0..65535 desktop coordinates.
fn to_abs(x: i32, y: i32) -> (i32, i32) {
    unsafe {
        let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (vw, vh) = (GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2));
        (((x - vx) * 65535 + (vw - 1) / 2) / (vw - 1), ((y - vy) * 65535 + (vh - 1) / 2) / (vh - 1))
    }
}

const ABS: u32 = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;

/// Set while the macro is paused: no key or button goes down and the pointer doesn't move.
/// Letting go still works, so nothing is left held.
static HALTED: AtomicBool = AtomicBool::new(false);

pub fn set_halted(on: bool) {
    HALTED.store(on, Ordering::SeqCst);
}

pub fn halted() -> bool {
    HALTED.load(Ordering::SeqCst)
}

fn jump(x: i32, y: i32) -> bool {
    if halted() {
        return false;
    }
    let (ax, ay) = to_abs(x, y);
    mouse(ABS, ax, ay)
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Tiny xorshift for the glide's wobble; seeded from the clock.
fn rand01() -> f64 {
    use std::cell::Cell;
    thread_local!(static SEED: Cell<u64> = Cell::new(
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9E37_79B9, |d| d.as_nanos() as u64) | 1
    ));
    SEED.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

fn uniform(a: f64, b: f64) -> f64 {
    a + (b - a) * rand01()
}

/// A slightly bowed path to near the target: fast start, long slow finish.
fn path(start: (i32, i32), end: (i32, i32), jitter: f64, most: usize) -> Vec<(f64, f64)> {
    let (sx, sy) = (start.0 as f64, start.1 as f64);
    let tx = end.0 as f64 + uniform(-jitter, jitter);
    let ty = end.1 as f64 + uniform(-jitter, jitter);
    let dist = (tx - sx).hypot(ty - sy);
    let steps = ((dist / 18.0) as usize).clamp(8.min(most), most);
    let bow = uniform(-1.0, 1.0) * dist * 0.06;
    let (nx, ny) = if dist > 0.0 { (-(ty - sy) / dist, (tx - sx) / dist) } else { (0.0, 0.0) };
    let mut out: Vec<(f64, f64)> = (1..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let e = 1.0 - (1.0 - t).powi(4) * (1.0 + 4.0 * t);
            let k = (std::f64::consts::PI * e).sin() * bow;
            (sx + (tx - sx) * e + nx * k + uniform(-0.6, 0.6), sy + (ty - sy) * e + ny * k + uniform(-0.6, 0.6))
        })
        .collect();
    if let Some(last) = out.last_mut() {
        *last = (tx, ty);
    }
    out
}

/// How long a glide takes, and how long to rest on the target so Roblox registers the hover.
const GLIDE_S: f64 = 0.3;
const SETTLE_S: f64 = 0.15;

/// Glide the pointer to (x, y) the way a hand would. Roblox ignores clicks on
/// buttons it hasn't seen the pointer move onto, so jumping doesn't work.
pub fn glide(x: i32, y: i32) -> bool {
    let steps = path(cursor(), (x, y), 3.0, 12);
    let step = GLIDE_S / steps.len() as f64;
    let mut ok = true;
    for (i, (px, py)) in steps.iter().enumerate() {
        if halted() {
            return false; // stop where it is
        }
        ok &= jump(px.round() as i32, py.round() as i32);
        let wait = if i + 1 == steps.len() { SETTLE_S } else { step * uniform(0.8, 1.2) };
        std::thread::sleep(Duration::from_secs_f64(wait));
    }
    ok
}

/// Left button down/up. A press carries the pointer's position.
pub fn left(down: bool) -> bool {
    if !down {
        return mouse(MOUSEEVENTF_LEFTUP, 0, 0);
    }
    if halted() {
        return false;
    }
    let (x, y) = cursor();
    let (ax, ay) = to_abs(x, y);
    mouse(ABS | MOUSEEVENTF_LEFTDOWN, ax, ay)
}

/// Right button down/up where the pointer is (held, it turns Roblox's camera).
pub fn right(down: bool) -> bool {
    if !down {
        return mouse(MOUSEEVENTF_RIGHTUP, 0, 0);
    }
    if halted() {
        return false;
    }
    mouse(MOUSEEVENTF_RIGHTDOWN, 0, 0)
}

/// Move the pointer by (dx, dy), as a mouse would: what turns the camera while the right
/// button is held.
pub fn nudge(dx: i32, dy: i32) -> bool {
    if halted() {
        return false;
    }
    mouse(MOUSEEVENTF_MOVE, dx, dy)
}

/// Turn the wheel where the pointer is, `notches` clicks: positive scrolls down.
pub fn wheel(notches: i32) -> bool {
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    if halted() {
        return false;
    }
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: (-120 * notches) as _, dwFlags: MOUSEEVENTF_WHEEL, time: 0, dwExtraInfo: 0 },
        },
    })
}

/// A quick click where the pointer already is (reeling).
pub fn click() -> bool {
    let ok = left(true);
    std::thread::sleep(Duration::from_millis(10));
    left(false) && ok
}

/// Glide onto (x, y), then click with a short hold.
pub fn glide_click(x: i32, y: i32) -> bool {
    let ok = glide(x, y) && left(true);
    std::thread::sleep(Duration::from_millis(30));
    left(false) && ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_ends_near_target_and_moves_forward() {
        for _ in 0..50 {
            let p = path((0, 0), (500, 300), 3.0, 12);
            assert!((8..=12).contains(&p.len()));
            let (x, y) = *p.last().unwrap();
            assert!((x - 500.0).abs() <= 3.0 && (y - 300.0).abs() <= 3.0);
            assert!(p.windows(2).all(|w| w[1].0 >= w[0].0 - 2.0), "no backtracking");
        }
        // a short hop still takes several steps
        assert!(path((10, 10), (12, 11), 0.0, 12).len() >= 8);
    }
}

/// Where keys sit on a US keyboard (set 1 scan codes). Roblox reads positions, so
/// sending these works on any layout (AZERTY's Z is where W is, and that's what we want).
fn physical(vk: u16) -> Option<u16> {
    Some(match vk {
        0x57 => 0x11, // W
        0x41 => 0x1E, // A
        0x53 => 0x1F, // S
        0x44 => 0x20, // D
        0x45 => 0x12, // E
        0x4F => 0x18, // O
        0x52 => 0x13, // R
        0x20 => 0x39, // Space
        0x0D => 0x1C, // Enter
        0x1B => 0x01, // Esc
        0x10 | 0xA0 => 0x2A, // Shift
        _ => return None,
    })
}

/// Key down/up by virtual-key code, sent as the key's physical position (what Roblox reads).
pub fn key(vk: u16, down: bool) -> bool {
    let scan = physical(vk).unwrap_or_else(|| unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16);
    scan_key(scan, down)
}

/// Key down/up by scan code (physical position).
pub fn scan_key(scan: u16, down: bool) -> bool {
    if down && halted() {
        return false;
    }
    let flags = KEYEVENTF_SCANCODE | if down { 0 } else { KEYEVENTF_KEYUP };
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    })
}

fn vk_key(vk: u16, down: bool) -> bool {
    let flags = if down { 0 } else { KEYEVENTF_KEYUP };
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    })
}

fn vk_tap(vk: u16) {
    vk_key(vk, true);
    std::thread::sleep(Duration::from_millis(15));
    vk_key(vk, false);
    std::thread::sleep(Duration::from_millis(25));
}

const CF_UNICODETEXT: u32 = 13;

/// The clipboard's text, if it holds any.
fn clipboard_text() -> Option<Vec<u16>> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let out = if h.is_null() {
            None
        } else {
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                None
            } else {
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                let v = std::slice::from_raw_parts(p, n).to_vec();
                GlobalUnlock(h);
                Some(v)
            }
        };
        CloseClipboard();
        out
    }
}

/// Put text on the clipboard. False if the clipboard was busy.
fn set_clipboard(text: &[u16]) -> bool {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let bytes = (text.len() + 1) * 2;
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        let mut ok = false;
        if !mem.is_null() {
            let p = GlobalLock(mem) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(text.as_ptr(), p, text.len());
                *p.add(text.len()) = 0;
                GlobalUnlock(mem);
                ok = !SetClipboardData(CF_UNICODETEXT, mem).is_null(); // the clipboard owns it now
            }
        }
        CloseClipboard();
        ok
    }
}

/// Paste text into the focused box, replacing what's there, then put the clipboard
/// back the way it was (its text, if it had any). Pasting, because typing drops
/// characters in Roblox's boxes.
pub fn paste_text(text: &str) -> bool {
    const CTRL: u16 = 0x11;
    const BACKSPACE: u16 = 0x08;
    const DELETE: u16 = 0x2E;
    let saved = clipboard_text();
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut ok = false;
    for _ in 0..5 {
        if set_clipboard(&wide) {
            ok = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50)); // someone else has it open
    }
    if ok {
        // clear whatever's in the box: select all, then backspace and delete for good measure
        vk_key(CTRL, true);
        vk_tap(0x41); // A
        vk_key(CTRL, false);
        for _ in 0..3 {
            vk_tap(BACKSPACE);
            vk_tap(DELETE);
        }
        vk_key(CTRL, true);
        vk_tap(0x56); // V
        vk_key(CTRL, false);
        std::thread::sleep(Duration::from_millis(150)); // Roblox reads it before we put the old one back
    }
    if let Some(old) = saved {
        set_clipboard(&old);
    }
    ok
}

/// A global hotkey, held for as long as this lives: a tap anywhere runs `on_press`.
/// Registered on its own thread (hotkeys arrive as messages to the thread that
/// registered them); dropping it unregisters and ends the thread.
pub struct HotKey {
    thread_id: Arc<AtomicU32>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Claim `vk` as a hotkey (no modifiers). None if another app already has it.
pub fn hotkey(vk: u16, on_press: impl Fn() + Send + 'static) -> Option<HotKey> {
    let thread_id = Arc::new(AtomicU32::new(0));
    let (ok_tx, ok_rx) = std::sync::mpsc::channel();
    let tid = thread_id.clone();
    let thread = std::thread::Builder::new()
        .name("hotkey".into())
        .spawn(move || unsafe {
            tid.store(GetCurrentThreadId(), Ordering::SeqCst);
            let ok = RegisterHotKey(std::ptr::null_mut(), 1, MOD_NOREPEAT, vk as u32) != 0;
            let _ = ok_tx.send(ok);
            if !ok {
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    on_press();
                }
            }
            UnregisterHotKey(std::ptr::null_mut(), 1);
        })
        .ok()?;
    if ok_rx.recv().unwrap_or(false) {
        Some(HotKey { thread_id, thread: Some(thread) })
    } else {
        let _ = thread.join();
        None
    }
}

impl Drop for HotKey {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.thread_id.load(Ordering::SeqCst), WM_QUIT, 0, 0) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Is a key held right now (anywhere, not just in our window)?
pub fn held(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}
