//! The pixel ruler: lines from the pointer to where the colour changes, on a still picture of the screen.
//! A click pins a measurement, and pins stay until the ruler closes. Nothing leaves the computer.
use crate::draw::{rect, Canvas};
use crate::edges::*;
use crate::looks::{Look, K};
use crate::{load, save, with};
use std::cell::RefCell;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const I_CLOSE: &str = "6 6 18 18;18 6 6 18";
/// How far the short line across each end reaches to both sides, in line widths. As in PowerToys.
const FOOT: i32 = 2;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Shape(Shape), Less, More, Mm, Clear, Close,
    /// The tool strip itself, which can be dragged out of the way.
    Strip,
    /// A pin's label, and which of its numbers if the pointer is on one.
    Pin(usize, Option<usize>),
}

struct Mark {
    shape: Shape,
    span: Span,
    at: (i32, i32),
    /// Pixels per millimetre on its screen, and that screen's place.
    scale: f64,
    screen: Span,
    /// How thick its lines are, so that they show on a sharp screen too.
    thick: i32,
    label: RECT,
    /// Each number's place, its words, and whether it is one that can be copied.
    words: Vec<(RECT, String, bool)>,
}

struct Pixels {
    hwnd: HWND,
    dpi: i32,
    look: Look,
    /// The screen as it was, and the same with everything drawn on it.
    shot: Canvas,
    shown: Canvas,
    corner: (i32, i32),
    choices: Choices,
    /// The screen the pointer is on.
    monitor: HMONITOR,
    screen: Span,
    scale: f64,
    at: (i32, i32),
    /// Where a box being drawn started.
    from: Option<(i32, i32)>,
    live: Option<Mark>,
    pins: Vec<Mark>,
    strip: RECT,
    buttons: Vec<(RECT, Act, String)>,
    hover: Option<Act>,
    pressed: Option<Act>,
    grab: Option<((i32, i32), RECT)>,
    /// Parts of wheel notches, which touchpads send.
    turned: i32,
    said: Option<(RECT, &'static str)>,
}

thread_local!(static PIXELS: RefCell<Option<Pixels>> = const { RefCell::new(None) });

fn pixels<R>(f: impl FnOnce(&mut Pixels) -> R) -> Option<R> {
    PIXELS.with(|o| o.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn register(module: HINSTANCE) {
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: w!("LightDockPixels"), ..Default::default() };
    unsafe { RegisterClassW(&class); }
}

pub fn close() {
    if let Some(h) = pixels(|p| p.hwnd) { unsafe { let _ = DestroyWindow(h); } }
}

/// Covers every screen with a still of itself. None if the screen can't be read.
pub fn open() -> Option<()> {
    if pixels(|_| ()).is_some() { return Some(()) }
    let (dpi, look, top) = with(|a| (a.dpi, a.looks.all().clone(), a.bar_end()))?;
    let fonts = [(look.get(K::TextNormal), look.get(K::WeightNormal)), (look.get(K::TextNormal), look.get(K::WeightStrong))];
    unsafe {
        // Whatever we just closed must be off the screen before the picture is taken.
        let _ = DwmFlush();
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let shot = Canvas::new(w, h, dpi, "", &[])?;
        let shown = Canvas::new(w, h, dpi, &look.font, &fonts)?;
        let screen = GetDC(None);
        let got = BitBlt(shot.dc, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
        ReleaseDC(None, screen);
        got.ok()?;
        // One row short of the whole screen: otherwise Windows takes it for a full-screen app and the dock pauses.
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("LightDockPixels"), w!("Pixel ruler"), WS_POPUP, x, y, w, h - 1, None, None, Some(GetModuleHandleW(None).ok()?.into()), None).ok()?;
        let mut p = Pixels {
            hwnd, dpi: dpi as i32, look, shot, shown, corner: (x, y), choices: Choices::parse(&load("pixels.txt")), monitor: HMONITOR::default(), screen: Span::between((0, 0), (w - 1, h - 1)), scale: 1.0,
            at: (0, 0), from: None, live: None, pins: Vec::new(), strip: RECT::default(), buttons: Vec::new(), hover: None, pressed: None, grab: None, turned: 0, said: None,
        };
        let size = p.strip_size();
        // In the middle of the main screen, which starts at 0,0 on the desktop, just under the dock.
        p.place_strip(-x + (GetSystemMetrics(SM_CXSCREEN) - size.0) / 2, -y + top.max(0) + p.px(10));
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        p.go(c.x - x, c.y - y);
        p.refresh(&[rect(0, 0, w, h)]);
        PIXELS.with(|o| *o.borrow_mut() = Some(p));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    Some(())
}

fn inside(r: &RECT, p: (i32, i32)) -> bool { (r.left..r.right).contains(&p.0) && (r.top..r.bottom).contains(&p.1) }

impl Mark {
    /// The thin parts it is drawn with. Their outer ends are exactly where the measurement ends.
    fn lines(&self) -> Vec<RECT> {
        let (s, (x, y), t) = (self.span, self.at, self.thick);
        let (w, h, foot) = (s.wide(), s.high(), FOOT * t);
        let (mx, my) = (x - (t - 1) / 2, y - (t - 1) / 2);
        let across = [rect(s.left, my, w, t), rect(s.left, my - foot, t, foot * 2 + t), rect(s.right + 1 - t, my - foot, t, foot * 2 + t)];
        let down = [rect(mx, s.top, t, h), rect(mx - foot, s.top, foot * 2 + t, t), rect(mx - foot, s.bottom + 1 - t, foot * 2 + t, t)];
        match self.shape {
            Shape::Cross => [across, down].concat(),
            Shape::Across => across.to_vec(),
            Shape::Down => down.to_vec(),
            Shape::Box => vec![rect(s.left, s.top, w, t), rect(s.left, s.bottom + 1 - t, w, t), rect(s.left, s.top, t, h), rect(s.right + 1 - t, s.top, t, h)],
        }
    }
    fn parts(&self) -> Vec<RECT> { let mut v = self.lines(); v.push(self.label); v }

    /// Both numbers, for pasting.
    fn both(&self) -> String {
        self.shape.sizes(self.span).into_iter().flatten().map(|n| n.to_string()).collect::<Vec<_>>().join(" × ")
    }
}

impl Pixels {
    fn px(&self, v: i32) -> i32 { (v * self.dpi + 48) / 96 }
    fn v(&self, k: K) -> i32 { self.px(self.look.get(k)) }
    fn c(&self, k: K) -> u32 { self.look.colour(k) }

    /// Puts the words of a mark beside its point, or on the other side near the edge of the screen.
    fn write(&self, m: &mut Mark) {
        let c = &self.shown;
        let (pad, line) = (self.v(K::ButtonPad) * 2 / 3 + 1, c.height(0));
        let sizes: Vec<i32> = m.shape.sizes(m.span).into_iter().flatten().collect();
        let mut rows = vec![(1, sizes.iter().map(|n| n.to_string()).collect::<Vec<_>>(), " px")];
        if self.choices.mm { rows.push((0, sizes.iter().map(|n| format!("{:.1}", *n as f64 / m.scale)).collect(), " mm")) }
        m.words.clear();
        let mut wide = 0;
        for (row, (font, numbers, unit)) in rows.iter().enumerate() {
            let mut x = pad;
            let mut put = |s: String, number: bool| {
                let w = c.width(*font, &s);
                m.words.push((rect(x, pad / 2 + row as i32 * line, w, line), s, number));
                x += w;
            };
            for (n, s) in numbers.iter().enumerate() {
                if n > 0 { put(" × ".into(), false) }
                put(s.clone(), true);
            }
            put(unit.to_string(), false);
            wide = wide.max(x + pad);
        }
        let (w, h, gap, s) = (wide, line * rows.len() as i32 + pad / 2 * 2, self.px(12), m.screen);
        let near = |v: i32, size: i32, first: i32, last: i32| (if v + gap + size > last { v - gap - size } else { v + gap }).max(first);
        let at = if m.shape == Shape::Box && self.from.is_none() { (m.span.right, m.span.bottom) } else { m.at };
        m.label = rect(near(at.0, w, s.left, s.right), near(at.1, h, s.top, s.bottom), w, h);
        for word in &mut m.words { word.0 = rect(word.0.left + m.label.left, word.0.top + m.label.top, word.0.right - word.0.left, line) }
    }

    fn mark(&self, shape: Shape, span: Span, at: (i32, i32)) -> Mark {
        let mut m = Mark { shape, span, at, scale: self.scale, screen: self.screen, thick: self.px(1).max(1), label: RECT::default(), words: Vec::new() };
        self.write(&mut m);
        m
    }

    /// The width and height of the tool strip, measured by laying it out.
    fn strip_size(&mut self) -> (i32, i32) { self.place_strip(0, 0); (self.strip.right - self.strip.left, self.strip.bottom - self.strip.top) }

    fn place_strip(&mut self, left: i32, top: i32) {
        let (pad, gap, tall) = (self.v(K::ButtonPad), self.v(K::ButtonGap), self.v(K::ButtonH));
        let edge = pad * 3 / 4;
        let mut x = left + edge;
        let mut list = Vec::new();
        let mut put = |act: Act, s: &str, w: i32, after: i32| {
            list.push((rect(x, top + edge, w, tall), act, s.to_string()));
            x += w + after;
        };
        let c = &self.shown;
        let wide = |s: &str| (c.width(0, s) + pad * 2).max(tall);
        for s in Shape::ALL { put(Act::Shape(s), s.name(), wide(s.name()), if s == Shape::Box { gap + pad } else { gap }) }
        put(Act::Less, "−", tall, 0);
        put(Act::Strip, &format!("Edge {}", self.choices.edge), c.width(0, "Edge 255") + pad, 0);
        put(Act::More, "+", tall, gap + pad);
        put(Act::Mm, "mm", wide("mm"), gap);
        put(Act::Clear, "Clear", wide("Clear"), gap);
        put(Act::Close, "", tall, edge);
        (self.strip, self.buttons) = (rect(left, top, x - left, tall + edge * 2), list);
    }

    fn at_spot(&self, p: (i32, i32)) -> Option<Act> {
        if inside(&self.strip, p) { return Some(self.buttons.iter().find(|b| inside(&b.0, p)).map_or(Act::Strip, |b| b.1)) }
        let n = self.pins.iter().rposition(|m| inside(&m.label, p))?;
        Some(Act::Pin(n, self.pins[n].words.iter().position(|w| w.2 && inside(&w.0, p))))
    }

    /// Draws parts of the screen again: the still, then everything on it.
    fn refresh(&self, parts: &[RECT]) {
        for r in parts {
            self.shown.clip(Some(*r));
            self.shown.each(*r, |x, y, p| *p = self.shot.pixel(x, y) | 0xFF00_0000);
            for (n, m) in self.pins.iter().enumerate() { self.draw(m, Some(n)) }
            if let Some(m) = &self.live { self.draw(m, None) }
            self.draw_strip();
            if let Some((r, s)) = &self.said {
                self.shown.round(*r, self.v(K::RoundButton), self.c(K::CButtonOn));
                self.shown.text(0, s, RECT { left: r.left + self.v(K::ButtonPad) / 2, ..*r }, self.c(K::CText));
            }
            unsafe { let _ = InvalidateRect(Some(self.hwnd), Some(r), false); }
        }
        self.shown.clip(None);
    }

    fn draw(&self, m: &Mark, pin: Option<usize>) {
        let c = &self.shown;
        for r in m.lines() { c.fill(r, self.c(K::CPixels) & 0xFF_FFFF) }
        if c.seen(m.label).is_none() { return }
        let round = self.v(K::RoundButton);
        c.round(m.label, round, self.c(K::CPopup));
        c.outline(m.label, round, self.v(K::Border), self.c(K::CBorder));
        let first = m.words.first().map_or(0, |w| w.0.top);
        for (n, (r, s, number)) in m.words.iter().enumerate() {
            if pin.is_some() && self.hover == pin.map(|p| Act::Pin(p, Some(n))) { c.round(*r, round, self.c(K::CButtonHover)) }
            let main = r.top == first;
            c.text(main as usize, s, RECT { right: r.right + 4, ..*r }, self.c(if main && *number { K::CText } else { K::CLabel }));
        }
    }

    fn draw_strip(&self) {
        let c = &self.shown;
        if c.seen(self.strip).is_none() { return }
        let (round, q) = (self.v(K::RoundPopup), self.v(K::RoundButton));
        c.round(self.strip, round, self.c(K::CPopup));
        c.outline(self.strip, round, self.v(K::Border), self.c(K::CBorder));
        for (r, act, s) in &self.buttons {
            let picked = *act == Act::Shape(self.choices.shape) || (*act == Act::Mm && self.choices.mm);
            let over = self.hover == Some(*act);
            match act {
                Act::Strip => {}
                Act::Close => if over { c.round(*r, q, self.c(K::CHover)) },
                _ => c.round(*r, q, self.c(if picked { K::CButtonOn } else if over { K::CButtonHover } else { K::CButton })),
            }
            if *act == Act::Close {
                let art = self.v(K::IconPopup).min(r.bottom - r.top);
                c.icon(I_CLOSE, (r.left + r.right - art) / 2, (r.top + r.bottom - art) / 2, art, self.c(K::CIcon));
            } else {
                c.text(0, s, RECT { left: r.left + (r.right - r.left - c.width(0, s)) / 2, right: r.right + 4, ..*r }, self.c(K::CText));
            }
        }
    }

    /// Follows the pointer: finds the screen, what is under it, and measures from there.
    fn go(&mut self, x: i32, y: i32) {
        self.at = (x.clamp(0, self.shot.w - 1), y.clamp(0, self.shot.h - 2));
        // A box stays on the screen it was started on.
        if self.from.is_none() {
            unsafe {
                let m = MonitorFromPoint(POINT { x: self.at.0 + self.corner.0, y: self.at.1 + self.corner.1 }, MONITOR_DEFAULTTONEAREST);
                if m != self.monitor {
                    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    let _ = GetMonitorInfoW(m, &mut i);
                    let r = i.rcMonitor;
                    let (cx, cy) = self.corner;
                    (self.monitor, self.scale) = (m, crate::ruler::scale_on(m));
                    self.screen = Span { left: r.left - cx, top: r.top - cy, right: r.right - cx - 1, bottom: r.bottom - cy - 1 };
                }
            }
        }
        self.measure();
    }

    fn measure(&mut self) {
        let mut parts: Vec<RECT> = self.live.iter().flat_map(|m| m.parts()).collect();
        let hover = if self.from.is_some() { None } else { self.at_spot(self.at) };
        if hover != self.hover {
            for a in [self.hover, hover].into_iter().flatten() {
                match a { Act::Pin(n, _) => parts.extend(self.pins.get(n).map(|m| m.label)), _ => parts.push(self.strip) }
            }
            self.hover = hover;
        }
        let s = self.screen;
        self.at = (self.at.0.clamp(s.left, s.right), self.at.1.clamp(s.top, s.bottom));
        self.live = match (hover, self.choices.shape, self.from) {
            (Some(_), ..) | (_, Shape::Box, None) => None,
            (_, Shape::Box, Some(from)) => Some(self.mark(Shape::Box, Span::between(from, self.at), self.at)),
            (_, shape, _) => Some(self.mark(shape, reach(|x, y| self.shot.pixel(x, y), s, self.at, self.choices.edge), self.at)),
        };
        parts.extend(self.live.iter().flat_map(|m| m.parts()));
        self.refresh(&parts);
    }

    /// Keeps the current measurement, and returns what to copy and where to say so.
    fn pin(&mut self) -> Option<(String, RECT)> {
        let live = self.live.take()?;
        self.from = None;
        let mut m = Mark { words: Vec::new(), ..live };
        let old = m.label;
        self.write(&mut m);
        let got = (m.both(), m.label);
        let mut parts = m.parts();
        parts.push(old);
        self.pins.push(m);
        self.refresh(&parts);
        Some(got)
    }

    fn say(&mut self, near: RECT, s: &'static str) {
        self.quiet();
        let (w, h) = (self.shown.width(0, s) + self.v(K::ButtonPad), self.shown.height(0) + self.px(4));
        let top = if near.top - h - 2 < self.screen.top { near.bottom + 2 } else { near.top - h - 2 };
        let r = rect(near.left.min(self.screen.right - w), top, w, h);
        self.said = Some((r, s));
        self.refresh(&[r]);
    }
    fn quiet(&mut self) { if let Some((r, _)) = self.said.take() { self.refresh(&[r]) } }

    /// The newest pin under the pointer, by its label or its lines.
    fn pin_at(&self, p: (i32, i32)) -> Option<usize> {
        let near = |r: &RECT| inside(&RECT { left: r.left - 3, top: r.top - 3, right: r.right + 3, bottom: r.bottom + 3 }, p);
        self.pins.iter().rposition(|m| inside(&m.label, p)).or_else(|| self.pins.iter().rposition(|m| m.lines().iter().any(near)))
    }
    fn remove(&mut self, n: usize) {
        let parts = self.pins.remove(n).parts();
        self.hover = None;
        self.refresh(&parts);
        self.measure();
    }

    fn act(&mut self, act: Act) {
        let old = self.strip;
        let mut all = false;
        match act {
            Act::Shape(s) => self.choices.shape = s,
            Act::Less => self.choices.step(-1),
            Act::More => self.choices.step(1),
            Act::Mm => {
                self.choices.mm ^= true;
                let mut pins = std::mem::take(&mut self.pins);
                for m in &mut pins { self.write(m) }
                self.pins = pins;
                all = true;
            }
            Act::Clear => { self.pins.clear(); all = true }
            Act::Close | Act::Strip | Act::Pin(..) => return,
        }
        self.place_strip(old.left, old.top);
        self.measure();
        self.refresh(&[if all { rect(0, 0, self.shot.w, self.shot.h) } else { self.strip }]);
    }
}

/// Copies with the ruler free, because Windows may send messages meanwhile.
fn copy(hwnd: HWND, s: String, near: RECT) {
    let done = crate::drag::copy(hwnd, &[crate::store::Thing::Text(s)]).is_ok();
    pixels(|p| p.say(near, if done { "Copied" } else { "Not copied" }));
    unsafe { SetTimer(Some(hwnd), 1, 1200, None); }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    match msg {
        WM_MOUSEMOVE => { pixels(|p| match p.grab {
            Some((from, r)) => {
                let old = p.strip;
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                p.place_strip((r.left + x - from.0).clamp(0, (p.shot.w - w).max(0)), (r.top + y - from.1).clamp(0, (p.shot.h - h).max(0)));
                p.refresh(&[old, p.strip]);
            }
            None => p.go(x, y),
        }); }
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(hwnd); }
            pixels(|p| {
                p.go(x, y);
                p.pressed = p.hover;
                match p.hover {
                    Some(Act::Strip) => p.grab = Some(((x, y), p.strip)),
                    None if p.choices.shape == Shape::Box => { p.from = Some(p.at); p.measure() }
                    _ => {}
                }
            });
        }
        WM_LBUTTONUP => {
            if unsafe { GetCapture() } != hwnd { return LRESULT(0) }
            let mut end = false;
            let got = pixels(|p| {
                if p.grab.take().is_some() { p.pressed = None; p.go(x, y); return None }
                p.go(x, y);
                match (p.pressed.take(), p.hover) {
                    (None, None) => {
                        // A click without a drag is no box.
                        if let Some(f) = p.from { if (p.at.0 - f.0).abs().max((p.at.1 - f.1).abs()) < 2 { p.from = None; p.measure(); return None } }
                        p.pin()
                    }
                    (Some(a), Some(b)) if a == b => match a {
                        Act::Pin(n, part) => {
                            let m = &p.pins[n];
                            // Pixels go out as a bare number, millimetres with their unit.
                            let word = part.map(|w| &m.words[w]);
                            Some((word.map_or(m.both(), |w| if w.0.top == m.words[0].0.top { w.1.clone() } else { format!("{} mm", w.1) }), m.label))
                        }
                        Act::Close => { end = true; None }
                        a => { p.act(a); None }
                    },
                    _ => None,
                }
            }).flatten();
            unsafe { let _ = ReleaseCapture(); }
            if end { close() }
            if let Some((s, near)) = got { copy(hwnd, s, near) }
        }
        WM_CAPTURECHANGED => { pixels(|p| { p.grab = None; p.pressed = None; if p.from.take().is_some() { p.measure() } }); }
        WM_RBUTTONUP => { pixels(|p| if p.from.is_none() { if let Some(n) = p.pin_at((x, y)) { p.remove(n) } }); }
        WM_MOUSEWHEEL => { pixels(|p| {
            p.turned += (wp.0 >> 16) as i16 as i32;
            let steps = p.turned / 120;
            p.turned -= steps * 120;
            if steps != 0 { p.choices.step(steps); p.place_strip(p.strip.left, p.strip.top); p.measure(); p.refresh(&[p.strip]) }
        }); }
        WM_KEYDOWN => {
            let step = match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => {
                    if pixels(|p| p.from.take().map(|_| p.measure())).flatten().is_none() { close() }
                    return LRESULT(0);
                }
                VK_RETURN => {
                    if let Some((s, near)) = pixels(|p| if p.from.is_none() { p.pin() } else { None }).flatten() { copy(hwnd, s, near) }
                    return LRESULT(0);
                }
                VK_BACK | VK_DELETE => { pixels(|p| if let Some(n) = p.pins.len().checked_sub(1) { p.remove(n) }); return LRESULT(0) }
                k @ (VK_1 | VK_2 | VK_3 | VK_4) => { pixels(|p| if p.from.is_none() { p.act(Act::Shape(Shape::ALL[(k.0 - VK_1.0) as usize])) }); return LRESULT(0) }
                VK_LEFT => (-1, 0), VK_RIGHT => (1, 0), VK_UP => (0, -1), VK_DOWN => (0, 1),
                _ => return LRESULT(0),
            };
            // The arrow keys move the pointer by one pixel, for measuring exactly.
            let mut p = POINT::default();
            unsafe { let _ = GetCursorPos(&mut p); let _ = SetCursorPos(p.x + step.0, p.y + step.1); }
        }
        WM_TIMER => { unsafe { let _ = KillTimer(Some(hwnd), wp.0); } pixels(|p| p.quiet()); }
        WM_SETCURSOR if lp.0 as u32 & 0xffff == HTCLIENT => {
            let shape = match pixels(|p| p.hover).flatten() { None => IDC_CROSS, Some(Act::Pin(..)) => IDC_HAND, Some(Act::Strip) => IDC_SIZEALL, _ => IDC_ARROW };
            unsafe { if let Ok(c) = LoadCursorW(None, shape) { SetCursor(Some(c)); } }
            return LRESULT(1);
        }
        // The screen changed size, so the still no longer fits it.
        WM_DISPLAYCHANGE => close(),
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let r = ps.rcPaint;
            pixels(|p| { let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(p.shown.dc), r.left, r.top, SRCCOPY); });
            let _ = EndPaint(hwnd, &ps);
        },
        WM_DESTROY => { PIXELS.with(|o| if let Ok(mut o) = o.try_borrow_mut() {
            if let Some(p) = o.take() { if !save("pixels.txt", &p.choices.text()) { with(|a| a.say("Pixel ruler's settings not saved".into())); } }
        }); }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
