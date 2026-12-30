//! Picking a colour or grabbing text: a still picture of the screen is laid over it until the choice
//! is made, then released. Nothing leaves the laptop.
use crate::draw::Canvas;
use crate::helper::Picture;
use crate::recent::hex;
use crate::looks::{Look, K};
use crate::with;
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Tool { Text, Colour }

pub enum Picked { Colour(u32), Text(Picture) }

/// The magnifier shows this many screen pixels across, each this many wide.
const SEEN: i32 = 11;
const ZOOM: i32 = 11;

struct Overlay {
    tool: Tool,
    hwnd: HWND,
    shot: Canvas,
    /// The same picture, darker, for everything outside the box being drawn.
    dim: Option<Canvas>,
    lens: Option<Canvas>,
    look: Look,
    from: Option<(i32, i32)>,
    at: (i32, i32),
}

thread_local!(static OVER: RefCell<Option<Overlay>> = const { RefCell::new(None) });

fn over<R>(f: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    OVER.with(|o| o.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn register(module: HINSTANCE) {
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: w!("LightDockPick"), hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&class);
    }
}

/// Covers every screen with a still of itself.
pub fn open(tool: Tool) -> Option<()> {
    if over(|_| ()).is_some() { return None }
    let (dpi, look) = with(|a| (a.dpi, a.looks.all().clone()))?;
    let font = [(look.get(K::TextNormal), look.get(K::WeightNormal))];
    unsafe {
        // Whatever we just closed must be off the screen before the picture is taken.
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let shot = Canvas::new(w, h, dpi, &look.font, &font)?;
        let screen = GetDC(None);
        let got = BitBlt(shot.dc, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
        ReleaseDC(None, screen);
        got.ok()?;
        let module = GetModuleHandleW(None).ok()?;
        let title = if tool == Tool::Text { w!("Grab text") } else { w!("Pick a colour") };
        // One row short of the whole screen: otherwise Windows takes it for a full-screen app and the dock pauses.
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("LightDockPick"), title, WS_POPUP, x, y, w, h - 1, None, None, Some(module.into()), None).ok()?;
        let px = |v: i32| (v * dpi as i32 + 48) / 96;
        let (mut dim, mut lens) = (None, None);
        if tool == Tool::Text {
            if let Some(d) = Canvas::new(w, h, dpi, &look.font, &font) {
                let all = RECT { right: w, bottom: h, ..Default::default() };
                d.each(all, |x, y, p| *p = shot.pixel(x, y) >> 1 & 0x7F7F7F);
                let s = "Drag a box over the text to copy. Esc cancels.";
                let wide = d.width(0, s) + px(32);
                // In the middle of the main screen, which starts at 0,0 on the desktop.
                let left = -x + (GetSystemMetrics(SM_CXSCREEN) - wide) / 2;
                let (top, q) = (-y + px(look.get(K::BarHeight) + 24), px(look.get(K::RoundPopup)));
                let r = RECT { left, top, right: left + wide, bottom: top + d.height(0) + px(look.get(K::ButtonPad)) * 2 };
                d.round(r, q, look.colour(K::CPopup));
                d.outline(r, q, px(look.get(K::Border)), look.colour(K::CBorder));
                d.text(0, s, RECT { left: left + px(16), ..r }, look.colour(K::CText));
                dim = Some(d);
            }
        } else {
            lens = Canvas::new(SEEN * ZOOM + 2, SEEN * ZOOM + 2 + px(look.get(K::TextNormal) * 2), dpi, &look.font, &font);
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let o = Overlay { tool, hwnd, shot, dim, lens, look, from: None, at: (p.x - x, p.y - y) };
        OVER.with(|c| *c.borrow_mut() = Some(o));
        over(|o| o.magnify());
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    Some(())
}

pub fn close() {
    if let Some(h) = over(|o| o.hwnd) { unsafe { let _ = DestroyWindow(h); } }
}

impl Overlay {
    fn chosen(&self) -> RECT {
        let ((x, y), (a, b)) = (self.at, self.from.unwrap_or(self.at));
        RECT { left: x.min(a), top: y.min(b), right: x.max(a), bottom: y.max(b) }
    }

    /// Where the magnifier sits: beside the pointer, and on the other side near an edge.
    fn lens_at(&self) -> Option<RECT> {
        let l = self.lens.as_ref()?;
        let place = |v: i32, size: i32, all: i32| if v + 20 + size > all { v - 20 - size } else { v + 20 };
        let (x, y) = (place(self.at.0, l.w, self.shot.w), place(self.at.1, l.h, self.shot.h));
        Some(RECT { left: x, top: y, right: x + l.w, bottom: y + l.h })
    }

    fn magnify(&self) {
        let Some(l) = &self.lens else { return };
        let side = SEEN * ZOOM + 2;
        l.fill(RECT { right: l.w, bottom: l.h, ..Default::default() }, self.look.colour(K::CPopup) & 0xFF_FFFF);
        for y in 0..SEEN {
            for x in 0..SEEN {
                let c = self.shot.pixel(self.at.0 + x - SEEN / 2, self.at.1 + y - SEEN / 2);
                l.fill(RECT { left: 1 + x * ZOOM, top: 1 + y * ZOOM, right: 1 + (x + 1) * ZOOM, bottom: 1 + (y + 1) * ZOOM }, c);
            }
        }
        // The middle pixel is the one that will be picked: a dark and a light ring show on any colour.
        let m = SEEN / 2 * ZOOM;
        l.outline(RECT { left: m, top: m, right: m + ZOOM + 2, bottom: m + ZOOM + 2 }, 0, 1, 0);
        l.outline(RECT { left: m - 1, top: m - 1, right: m + ZOOM + 3, bottom: m + ZOOM + 3 }, 0, 1, 0xFFFFFF);
        l.outline(RECT { right: l.w, bottom: l.h, ..Default::default() }, 0, 1, self.look.colour(K::CIcon));
        let s = hex(self.shot.pixel(self.at.0, self.at.1));
        l.text(0, &s, RECT { left: (l.w - l.width(0, &s)) / 2, top: side, right: l.w, bottom: l.h - 2 }, self.look.colour(K::CText));
    }

    fn redraw(&self, r: Option<RECT>) {
        let Some(mut r) = r else { return };
        (r.left, r.top, r.right, r.bottom) = (r.left - 2, r.top - 2, r.right + 2, r.bottom + 2);
        unsafe { let _ = InvalidateRect(Some(self.hwnd), Some(&r), false); }
    }

    fn mark(&self) -> Option<RECT> { if self.tool == Tool::Colour { self.lens_at() } else { self.from.map(|_| self.chosen()) } }

    fn go(&mut self, x: i32, y: i32) {
        self.redraw(self.mark());
        self.at = (x.clamp(0, self.shot.w - 1), y.clamp(0, self.shot.h - 1));
        self.magnify();
        self.redraw(self.mark());
    }

    fn paint(&self, dc: HDC) {
        let put = |c: &Canvas, r: RECT, x: i32, y: i32| unsafe { let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(c.dc), x, y, SRCCOPY); };
        let all = RECT { right: self.shot.w, bottom: self.shot.h, ..Default::default() };
        // Each part of the screen is drawn once only, so nothing flickers.
        if let Some(r) = self.mark() {
            match &self.lens {
                Some(l) => put(l, r, 0, 0),
                None => {
                    put(&self.shot, r, r.left, r.top);
                    unsafe {
                        let b = CreateSolidBrush(crate::draw::bgr(self.look.colour(K::COn)));
                        FrameRect(dc, &r, b);
                        let _ = DeleteObject(b.into());
                    }
                }
            }
            unsafe { ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom); }
        }
        put(self.dim.as_ref().unwrap_or(&self.shot), all, 0, 0);
    }

    fn result(&self) -> Option<Picked> {
        if self.tool == Tool::Colour { return Some(Picked::Colour(self.shot.pixel(self.at.0, self.at.1))) }
        let r = self.chosen();
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if self.from.is_none() || w < 8 || h < 8 { return None }
        let mut pixels = Vec::with_capacity((w * h) as usize);
        self.shot.each(r, |_, _, p| pixels.push(*p));
        Some(Picked::Text(Picture { w: w as usize, h: h as usize, pixels }))
    }
}

fn finish() {
    match over(|o| o.result()).flatten() {
        Some(p) => { close(); crate::picked(p); }
        // Too small a box to hold text: let the person try again.
        None => { over(|o| { o.redraw(o.mark()); o.from = None; }); }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    match msg {
        WM_MOUSEMOVE => { over(|o| o.go(x, y)); }
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(hwnd); }
            over(|o| { o.go(x, y); if o.tool == Tool::Text { o.from = Some(o.at) } });
        }
        WM_LBUTTONUP => {
            let ours = unsafe { GetCapture() } == hwnd;
            unsafe { let _ = ReleaseCapture(); }
            if ours { over(|o| o.go(x, y)); finish() }
        }
        WM_RBUTTONUP => close(),
        WM_KEYDOWN => {
            let step = match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => { close(); return LRESULT(0) }
                VK_RETURN if over(|o| o.tool) == Some(Tool::Colour) => { finish(); return LRESULT(0) }
                VK_LEFT => (-1, 0), VK_RIGHT => (1, 0), VK_UP => (0, -1), VK_DOWN => (0, 1),
                _ => return LRESULT(0),
            };
            // The arrow keys move the pointer by one pixel, for picking exactly.
            let mut p = POINT::default();
            unsafe { let _ = GetCursorPos(&mut p); let _ = SetCursorPos(p.x + step.0, p.y + step.1); }
        }
        WM_ACTIVATE if wp.0 & 0xffff == 0 => unsafe {
            // Another window came forward, so the still picture must not stay in its way.
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        },
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            over(|o| o.paint(dc));
            let _ = EndPaint(hwnd, &ps);
        },
        WM_DESTROY => { OVER.with(|o| if let Ok(mut o) = o.try_borrow_mut() { *o = None }); }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
