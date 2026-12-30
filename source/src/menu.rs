//! Right-click menus, drawn by us so that they follow the looks.
use crate::draw::{rect, Canvas};
use crate::layer::{self, Shadow};
use crate::looks::{Look, K};
use crate::with;
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Menu {
    hwnd: HWND,
    canvas: Canvas,
    look: Look,
    dpi: i32,
    /// Each entry's number and words. Number 0 is a plain label.
    list: Vec<(usize, String)>,
    row: i32,
    /// The gap above the first entry.
    edge: i32,
    hover: Option<usize>,
    done: Option<usize>,
}

thread_local!(static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) });

fn menu<R>(f: impl FnOnce(&mut Menu) -> R) -> Option<R> { MENU.with(|m| m.try_borrow_mut().ok()?.as_mut().map(f)) }

pub fn register(module: HINSTANCE, cursor: HCURSOR) {
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: w!("LightDockMenu"), hCursor: cursor, ..Default::default() }); }
}

impl Menu {
    fn v(&self, k: K) -> i32 { (self.look.get(k) * self.dpi + 48) / 96 }
    fn draw(&self) {
        let (c, l) = (&self.canvas, &self.look);
        c.ground(rect(0, 0, c.w, c.h), self.v(K::RoundPopup), l.colour(K::CPopup), self.v(K::Border), l.colour(K::CBorder));
        let pad = self.v(K::ButtonPad);
        for (n, (id, s)) in self.list.iter().enumerate() {
            let r = rect(self.edge, self.edge + n as i32 * self.row, c.w - self.edge * 2, self.row);
            if self.hover == Some(n) { c.round(r, self.v(K::RoundButton), l.colour(K::CButtonHover)) }
            c.text(0, s, RECT { left: r.left + pad, right: r.right - pad / 2, ..r }, if *id == 0 { l.faint() } else { l.colour(K::CText) });
        }
        layer::show(self.hwnd, c, None, c.w, c.h);
    }
    /// The entry at a place, if it can be picked.
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || x >= self.canvas.w || y < self.edge { return None }
        let n = ((y - self.edge) / self.row) as usize;
        self.list.get(n).filter(|e| e.0 != 0).map(|_| n)
    }
    fn go(&mut self, by: isize) {
        let len = self.list.len() as isize;
        let mut n = self.hover.map_or(if by > 0 { -1 } else { len }, |n| n as isize);
        for _ in 0..len {
            n = (n + by).rem_euclid(len);
            if self.list[n as usize].0 != 0 { self.hover = Some(n as usize); break }
        }
        self.draw();
    }
}

/// Shows a menu at the pointer and returns the number picked, or 0. An entry numbered 0 is a plain label.
/// It handles messages itself until it closes, so the app must not be borrowed here.
pub fn choose(entries: &[(usize, String)]) -> usize {
    if menu(|_| ()).is_some() || entries.is_empty() { return 0 }
    let Some((look, dpi)) = with(|a| (a.looks.all().clone(), a.dpi as i32)) else { return 0 };
    let v = |k: K| (look.get(k) * dpi + 48) / 96;
    let list: Vec<(usize, String)> = entries.iter().map(|(n, s)| (*n, s.replace(['\t', '\r', '\n'], " "))).collect();
    let fonts = [(look.get(K::TextNormal), look.get(K::WeightNormal))];
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m);
        let s = m.rcMonitor;
        let Some(ruler) = Canvas::new(1, 1, dpi as u32, &look.font, &fonts) else { return 0 };
        let row = v(K::ButtonH).max(ruler.height(0) + 2);
        let edge = v(K::Border) + v(K::PopTop) / 4;
        let wide = list.iter().map(|e| ruler.width(0, &e.1)).max().unwrap_or(0) + v(K::ButtonPad) * 2 + edge * 2 + 4;
        let (wide, high) = (wide.clamp(v(K::ButtonH) * 3, (s.right - s.left).min(600 * dpi / 96)), row * list.len() as i32 + edge * 2);
        let x = p.x.min(s.right - wide).max(s.left);
        let y = if p.y + high > s.bottom { (p.y - high).max(s.top) } else { p.y };
        let Some(canvas) = Canvas::new(wide, high, dpi as u32, &look.font, &fonts) else { return 0 };
        let Ok(module) = GetModuleHandleW(None) else { return 0 };
        let Ok(hwnd) = CreateWindowExW(layer::STYLE, w!("LightDockMenu"), w!("Menu"), WS_POPUP, x, y, wide, high, None, None, Some(module.into()), None) else { return 0 };
        layer::glass(hwnd, look.on(K::Glass), look.get(K::RoundPopup) > 0);
        let _shadow = Shadow::around(Some(hwnd), rect(x, y, wide, high), v(K::RoundPopup), v(K::ShadowPopup), look.colour(K::CShadow));
        let m = Menu { hwnd, canvas, look, dpi, list, row, edge, hover: None, done: None };
        m.draw();
        MENU.with(|c| *c.borrow_mut() = Some(m));
        let before = GetForegroundWindow();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        // With the mouse held, a click anywhere else comes here too and closes the menu.
        SetCapture(hwnd);
        let mut msg = MSG::default();
        while menu(|m| m.done).flatten().is_none() {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                PostQuitMessage(0);
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let done = MENU.with(|c| c.borrow_mut().take()).and_then(|m| m.done).unwrap_or(0);
        // Focus goes back only if the menu still had it.
        let ours = GetForegroundWindow() == hwnd;
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
        if ours && !before.is_invalid() { let _ = SetForegroundWindow(before); }
        done
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    let end = |n: usize| { menu(|m| m.done = Some(n)); };
    match msg {
        WM_MOUSEMOVE => { menu(|m| { let n = m.at(x, y); if n != m.hover { m.hover = n; m.draw() } }); }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => if menu(|m| (0..m.canvas.w).contains(&x) && (0..m.canvas.h).contains(&y)) == Some(false) { end(0) },
        WM_LBUTTONUP | WM_RBUTTONUP => if let Some(n) = menu(|m| m.at(x, y).map(|n| m.list[n].0)).flatten() { end(n) },
        WM_CAPTURECHANGED => end(menu(|m| m.done).flatten().unwrap_or(0)),
        WM_ACTIVATE if wp.0 & 0xffff == 0 => end(menu(|m| m.done).flatten().unwrap_or(0)),
        WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_ESCAPE => end(0),
            VK_DOWN => { menu(|m| m.go(1)); }
            VK_UP => { menu(|m| m.go(-1)); }
            VK_RETURN | VK_SPACE => if let Some(n) = menu(|m| m.hover.map(|n| m.list[n].0)).flatten() { end(n) },
            _ => {}
        },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
