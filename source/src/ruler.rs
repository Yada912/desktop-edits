//! The screen ruler: a rectangle at real-life size, with the marks outside its edges so that paper
//! laid on it doesn't hide them, and a strip with the numbers beside it.
use crate::draw::Canvas;
use crate::measure::*;
use crate::layer;
use crate::looks::{Look, K};
use crate::{load, save, with};
use std::cell::RefCell;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const I_CLOSE: &str = "6 6 18 18;18 6 6 18";

const SMALL: usize = 0;
const NORMAL: usize = 1;
const BOLD: usize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Close, Unit(Unit), Auto, Card, Save, Cancel,
    /// Copies one number: width, length, diagonal or angle. The flag tells the strip's from the rectangle's.
    Copy(usize, bool),
}

/// What the mouse is over: a button, or part of the ruler with the edges it would move (0 moves it all).
#[derive(Clone, Copy, PartialEq)]
enum Spot { Button(Act), Edge(u8) }

struct Ruler {
    hwnd: HWND,
    dpi: i32,
    look: Look,
    saved: Saved,
    /// The measured rectangle, in screen pixels.
    area: Area,
    /// Pixels per millimetre, and whether that was checked against a card.
    scale: f64,
    checked: bool,
    /// While matching a bank card: the rectangle to go back to afterwards.
    card: Option<Area>,
    screen: (String, RECT),
    /// Kept while open and only replaced when a bigger one is needed.
    canvas: Option<Canvas>,
    /// A tiny drawing with the same fonts, for measuring words before anything is drawn.
    words: Canvas,
    /// The window's own corner on the screen, and the strip and buttons measured from there.
    corner: (i32, i32),
    strip: RECT,
    hits: Vec<(RECT, Act)>,
    /// The numbers inside the rectangle. Paper may lie on them, so a finger doesn't press them.
    labels: Vec<(RECT, Act)>,
    /// The number that was just clicked, and what it says instead for a moment.
    said: Option<(Act, &'static str)>,
    hover: Option<Act>,
    grab: Option<(Spot, POINT, Area)>,
}

thread_local!(static RULER: RefCell<Option<Ruler>> = const { RefCell::new(None) });

fn ruler<R>(f: impl FnOnce(&mut Ruler) -> R) -> Option<R> {
    RULER.with(|o| o.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn register(module: HINSTANCE) {
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: w!("LightDockRuler"), ..Default::default() };
    unsafe { RegisterClassW(&class); }
}

pub fn close() {
    if let Some(h) = ruler(|r| r.hwnd) { unsafe { let _ = DestroyWindow(h); } }
}

/// The description a screen's maker stored in it, which Windows keeps in the registry.
fn stored(name: PCWSTR) -> Option<Vec<u8>> {
    unsafe {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // Asked this way, the name is \\?\DISPLAY#model#place#{...}, and the registry has the same parts.
        if !EnumDisplayDevicesW(name, 0, &mut d, EDD_GET_DEVICE_INTERFACE_NAME).as_bool() { return None }
        let id = String::from_utf16_lossy(&d.DeviceID);
        let mut parts = id.split('#');
        let (_, model, place) = (parts.next()?, parts.next()?, parts.next()?);
        let key = HSTRING::from(format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{model}\\{place}\\Device Parameters"));
        let mut bytes = vec![0u8; 1024];
        let mut size = bytes.len() as u32;
        RegGetValueW(HKEY_LOCAL_MACHINE, &key, w!("EDID"), RRF_RT_REG_BINARY, None, Some(bytes.as_mut_ptr() as *mut _), Some(&mut size)).ok().ok()?;
        bytes.truncate(size as usize);
        Some(bytes)
    }
}

/// Pixels per millimetre on a screen: matched to a bank card if that was done, else from the maker's size.
pub fn scale_on(m: HMONITOR) -> f64 {
    let (id, r, auto) = screen(m);
    Saved::parse(&load("ruler.txt")).scale(&id, (r.right - r.left, r.bottom - r.top)).unwrap_or(auto)
}

/// The screen a window or point is on: its lasting name, its place, and its scale as Windows reports it.
fn screen(m: HMONITOR) -> (String, RECT, f64) {
    unsafe {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO);
        let name = PCWSTR(i.szDevice.as_ptr());
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let _ = EnumDisplayDevicesW(name, 0, &mut d, 0);
        let wide = |s: &[u16]| String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]);
        let id = if d.DeviceID[0] != 0 { wide(&d.DeviceID) } else { wide(&i.szDevice) };
        let r = i.monitorInfo.rcMonitor;
        let size = (r.right - r.left, r.bottom - r.top);
        let scale = match stored(name).as_deref().and_then(makers_size) {
            Some(mm) => auto_scale(mm, size),
            None => {
                let dc = CreateDCW(name, name, None, None);
                let mm = GetDeviceCaps(Some(dc), HORZSIZE);
                let _ = DeleteDC(dc);
                size.0 as f64 / mm.max(1) as f64
            }
        };
        (id, r, if sensible(scale) { scale } else { 96.0 / 25.4 })
    }
}

fn fonts(l: &Look) -> [(i32, i32); 3] {
    let (n, b) = (l.get(K::WeightNormal), l.get(K::WeightStrong));
    [(l.get(K::TextMarks), n), (l.get(K::TextNormal), n), (l.get(K::TextValue), b)]
}

const AUTO: &str = "Auto size";
const MATCH: &str = "Bank card";
const CARD_HELP: [&str; 2] = ["Hold a bank card flat against the screen, over the box.", "Drag an edge until the box is exactly the card's size."];

/// Opens the ruler, or closes it if it is open. The screen's size is read again every time.
pub fn open() {
    if ruler(|_| ()).is_some() { return close() }
    let Some((bar, dpi, look)) = with(|a| (a.hwnd, a.dpi as i32, a.looks.all().clone())) else { return };
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let Ok(hwnd) = CreateWindowExW(layer::STYLE, w!("LightDockRuler"), w!("Screen ruler"), WS_POPUP, 0, 0, 10, 10, None, None, Some(module.into()), None) else { return };
        let fonts = fonts(&look);
        let Some(words) = Canvas::new(1, 1, dpi as u32, &look.font, &fonts) else { return };
        let mut r = Ruler {
            words,
            hwnd, dpi, look, saved: Saved::parse(&load("ruler.txt")), area: Area { x: 0, y: 0, w: 10, h: 10 }, scale: 1.0, checked: false, card: None,
            screen: (String::new(), RECT::default()), canvas: None, corner: (0, 0), strip: RECT::default(), hits: Vec::new(), labels: Vec::new(), said: None, hover: None, grab: None,
        };
        r.look(MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY));
        let s = r.screen.1;
        let fit = |mm: f64, room: i32| ((mm * r.scale).round() as i32).clamp(10, (room * 3 / 4).max(10));
        let (w, h) = (fit(r.saved.size.0, s.right - s.left), fit(r.saved.size.1, s.bottom - s.top));
        r.area = r.middle(w, h);
        RULER.with(|c| *c.borrow_mut() = Some(r));
        // Nothing shows until it is drawn.
        let _ = ShowWindow(hwnd, SW_SHOW);
        ruler(|r| r.draw());
        let _ = SetForegroundWindow(hwnd);
    }
}

impl Ruler {
    fn px(&self, v: i32) -> i32 { (v * self.dpi + 48) / 96 }
    fn v(&self, k: K) -> i32 { self.px(self.look.get(k)) }
    fn c(&self, k: K) -> u32 { self.look.colour(k) }

    fn middle(&self, w: i32, h: i32) -> Area {
        let s = self.screen.1;
        Area { x: (s.left + s.right - w) / 2, y: (s.top + s.bottom - h) / 2, w, h }
    }

    /// Takes on the scale of the screen the ruler is on.
    fn look(&mut self, m: HMONITOR) {
        let (id, r, reported) = screen(m);
        let known = self.saved.scale(&id, (r.right - r.left, r.bottom - r.top));
        (self.scale, self.checked, self.screen) = (known.unwrap_or(reported), known.is_some(), (id, r));
    }

    fn monitor(&self) -> HMONITOR {
        let a = self.area;
        unsafe { MonitorFromPoint(POINT { x: a.x + a.w / 2, y: a.y + a.h / 2 }, MONITOR_DEFAULTTONEAREST) }
    }

    /// Width, length, diagonal or angle, as shown.
    fn value(&self, n: usize) -> String {
        let (w, h) = (self.area.w as f64, self.area.h as f64);
        let (long, angle) = diagonal(w, h);
        if n == 3 { format!("{angle:.1}°") } else { self.saved.unit.say([w, h, long][n] / self.scale) }
    }

    /// What to write for a number: itself, or "Copied" right after a click on it.
    fn shown(&self, act: Act) -> String {
        match (self.said, act) { (Some((a, s)), _) if a == act => s.into(), (_, Act::Copy(n, _)) => self.value(n), _ => String::new() }
    }

    fn start_card(&mut self) {
        self.card = Some(self.area);
        self.area = self.middle((CARD.0 * self.scale).round() as i32, (CARD.1 * self.scale).round() as i32);
    }

    fn change(&mut self, held: u8, from: Area, dx: i32, dy: i32) {
        self.area = if self.card.is_some() { from.card(held, dx, dy) } else { from.dragged(held, dx, dy) };
        self.draw();
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Close | Act::Copy(..) => return,
            Act::Unit(u) => { self.saved.unit = u; self.keep(); }
            Act::Card => self.start_card(),
            Act::Auto => {
                let (old, a) = (self.scale, self.area);
                self.saved.forget(&self.screen.0);
                self.keep();
                self.look(self.monitor());
                let to = |v: i32| (v as f64 * self.scale / old).round().max(10.0) as i32;
                let (w, h) = (to(a.w), to(a.h));
                self.area = Area { x: a.x + (a.w - w) / 2, y: a.y + (a.h - h) / 2, w, h };
            }
            Act::Save | Act::Cancel => {
                let Some(back) = self.card.take() else { return };
                let new = self.area.w as f64 / CARD.0;
                let old = self.scale;
                if act == Act::Save && sensible(new) {
                    (self.scale, self.checked) = (new, true);
                    let s = &self.screen;
                    self.saved.learn(&s.0, (s.1.right - s.1.left, s.1.bottom - s.1.top), new);
                    self.keep();
                }
                // The ruler keeps its real size, so its size in pixels follows the new scale.
                let to = |v: i32| (v as f64 * self.scale / old).round().max(10.0) as i32;
                self.area = self.middle(to(back.w), to(back.h));
            }
        }
        self.draw();
    }

    fn keep(&self) {
        if !save("ruler.txt", &self.saved.text()) { with(|a| a.say("Ruler not saved".into())); }
    }

    fn spot(&self, x: i32, y: i32) -> Spot {
        let inside = |r: &RECT| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y);
        if let Some(h) = self.hits.iter().find(|h| inside(&h.0)) { return Spot::Button(h.1) }
        if inside(&self.strip) { return Spot::Edge(0) }
        if let Some(h) = self.labels.iter().find(|h| inside(&h.0)) { return Spot::Button(h.1) }
        let (x, y) = (x + self.corner.0 - self.area.x, y + self.corner.1 - self.area.y);
        let side = |v: i32, size: i32, low: u8, high: u8| if v < 0 { low } else if v >= size { high } else { 0 };
        Spot::Edge(side(x, self.area.w, LEFT, RIGHT) | side(y, self.area.h, TOP, BOTTOM))
    }

    /// Whether a point is where the paper lies: inside the rectangle, and not on the strip.
    fn on_paper(&self, x: i32, y: i32) -> bool {
        let s = &self.strip;
        matches!(self.spot(x, y), Spot::Edge(0) | Spot::Button(Act::Copy(_, false))) && !((s.left..s.right).contains(&x) && (s.top..s.bottom).contains(&y))
    }

    /// Where the strip goes: below the rectangle, else above, else inside it at the bottom.
    fn place_strip(&self, w: i32, h: i32, band: i32) -> RECT {
        let (a, s, gap) = (self.area, self.screen.1, self.px(6));
        let x = (a.x + (a.w - w) / 2).clamp(s.left + gap, (s.right - w - gap).max(s.left + gap));
        let (below, above) = (a.y + a.h + band + gap, a.y - band - gap - h);
        // The dock covers the top of the screen.
        let top = with(|a| a.bar_end()).unwrap_or(s.top).clamp(s.top, s.bottom) + 2;
        let y = if below + h <= s.bottom { below } else if above >= top { above } else { (a.y + a.h - h - gap).clamp(top, (s.bottom - h - gap).max(top)) };
        RECT { left: x, top: y, right: x + w, bottom: y + h }
    }

    /// How wide the edge with the marks is: room for the longest mark and a number.
    fn band(&self) -> i32 { self.px(13) + (self.words.height(SMALL) + self.px(4)).max(self.words.width(SMALL, "888") + self.px(4)) }
    fn button_width(&self, s: &str) -> i32 { self.words.width(NORMAL, s) + self.v(K::ButtonPad) * 2 }
    /// The width of one number in the strip.
    fn column(&self) -> i32 { self.words.width(BOLD, "888.8 mm").max(self.words.width(SMALL, "Diagonal")) + self.v(K::ButtonPad) }
    fn strip_size(&self) -> (i32, i32) {
        let (pad, gap, b) = (self.v(K::ButtonPad), self.v(K::ButtonGap), self.v(K::ButtonH));
        let line = self.words.height(NORMAL);
        if self.card.is_some() {
            let help = CARD_HELP.iter().map(|s| self.words.width(NORMAL, s)).max().unwrap_or(0);
            return (help + self.button_width("Save") + self.button_width("Cancel") + pad * 4 + gap * 2, (line * 2).max(b) + pad * 3 / 2);
        }
        let units: i32 = Unit::ALL.iter().map(|u| self.button_width(u.name()) + gap).sum();
        (self.column() * 4 + units + self.button_width(AUTO) + self.button_width(MATCH) + b + pad * 9 / 2 + gap * 3, (self.words.height(SMALL) + self.words.height(BOLD)).max(b) + pad * 3 / 2)
    }

    fn draw(&mut self) {
        let (band, u) = (self.band(), self.saved.unit);
        let strip = { let (w, h) = self.strip_size(); self.place_strip(w, h, band) };
        let a = self.area;
        let (l, t) = (strip.left.min(a.x - band), strip.top.min(a.y - band));
        let (w, h) = (strip.right.max(a.x + a.w + band) - l, strip.bottom.max(a.y + a.h + band) - t);
        if self.canvas.as_ref().is_none_or(|c| c.w < w || c.h < h) {
            let (cw, ch) = self.canvas.as_ref().map_or((0, 0), |c| (c.w, c.h));
            // Freed before the new one is made, so there are never two.
            self.canvas = None;
            self.canvas = Canvas::new(w.max(cw), h.max(ch), self.dpi as u32, &self.look.font, &fonts(&self.look));
        }
        let Some(c) = self.canvas.take() else { return };
        self.corner = (l, t);
        self.strip = RECT { left: strip.left - l, top: strip.top - t, right: strip.right - l, bottom: strip.bottom - t };
        c.clear(RECT { left: 0, top: 0, right: w, bottom: h });
        let (x, y) = (a.x - l, a.y - t);
        self.labels = self.draw_area(&c, x, y, band, u);
        self.draw_strip(&c, u);
        layer::show(self.hwnd, &c, Some((l, t)), w, h);
        self.canvas = Some(c);
    }

    fn draw_area(&self, c: &Canvas, x: i32, y: i32, band: i32, u: Unit) -> Vec<(RECT, Act)> {
        let a = self.area;
        let (right, end) = (x + a.w, y + a.h);
        c.round(RECT { left: x - band, top: y - band, right: right + band, bottom: end + band }, self.v(K::RoundPopup), self.c(K::CRuler));
        let inner = RECT { left: x, top: y, right, bottom: end };
        c.fill(inner, self.c(K::CPopup));
        if self.card.is_some() {
            c.outline(inner, 0, 1, self.c(K::COn));
            let s = "Match this box to a bank card";
            let n = c.width(NORMAL, s);
            if n + self.px(16) < a.w { c.text(NORMAL, s, RECT { left: x + (a.w - n) / 2, right, ..inner }, self.c(K::CText)) }
            return Vec::new();
        }
        let (gap, mid, big) = u.marks();
        let gap = gap * self.scale;
        for (across, size) in [(true, a.w), (false, a.h)] {
            for n in 0..=((size as f64 / gap + 1e-6) as usize) {
                let at = (n as f64 * gap).round() as i32;
                let (long, ink) = if n % big == 0 { (self.px(11), self.c(K::CText)) } else if n % mid == 0 { (self.px(8), self.c(K::CIcon)) } else { (self.px(5), self.c(K::CLabel)) };
                let numbered = (n % big == 0 && n > 0).then(|| u.number(n / big).to_string());
                if across {
                    let px = (x + at).min(right - 1);
                    c.fill(RECT { left: px, top: y - long, right: px + 1, bottom: y }, ink);
                    c.fill(RECT { left: px, top: end, right: px + 1, bottom: end + long }, ink);
                    if let Some(s) = numbered {
                        let left = px - c.width(SMALL, &s) / 2;
                        let h = c.height(SMALL);
                        for top in [y - self.px(12) - h, end + self.px(12)] { c.text(SMALL, &s, RECT { left, top, right: right + band, bottom: top + h }, self.c(K::CText)) }
                    }
                } else {
                    let py = (y + at).min(end - 1);
                    c.fill(RECT { left: x - long, top: py, right: x, bottom: py + 1 }, ink);
                    c.fill(RECT { left: right, top: py, right: right + long, bottom: py + 1 }, ink);
                    if let Some(s) = numbered {
                        let (top, n) = (py - self.px(8), c.width(SMALL, &s));
                        for left in [x - self.px(13) - n, right + self.px(13)] { c.text(SMALL, &s, RECT { left, top, right: left + n + 2, bottom: top + self.px(16) }, self.c(K::CText)) }
                    }
                }
            }
        }
        c.line((x, y), (right, end), 1.0, self.c(K::CBorder));
        c.line((x, end), (right, y), self.px(2) as f32, self.c(K::COn));
        let (_, angle) = diagonal(a.w as f64, a.h as f64);
        // The labels inside are a help only; the strip always has every number.
        if a.w < self.px(230) || a.h < self.px(130) { return Vec::new() }
        c.arc((x, end), self.px(34), angle as f32, self.c(K::COn));
        let mut hits = Vec::new();
        let mut label = |n: usize, mid: &dyn Fn(i32) -> (i32, i32)| {
            let act = Act::Copy(n, false);
            let s = self.shown(act);
            // As wide as the number even while it says "Copied", so nothing jumps.
            let (w, h) = (c.width(NORMAL, &s).max(c.width(NORMAL, &self.value(n))) + self.px(12), c.height(NORMAL) + self.px(4));
            let mid = mid(w);
            let r = RECT { left: mid.0 - w / 2, top: mid.1 - h / 2, right: mid.0 + w - w / 2, bottom: mid.1 + h - h / 2 };
            c.round(r, self.v(K::RoundButton), self.c(if self.hover == Some(act) { K::CButtonHover } else { K::CPopup }));
            c.text(NORMAL, &s, RECT { left: r.left + self.px(6), ..r }, self.c(K::CText));
            hits.push((r, act));
        };
        label(2, &|_| (x + a.w / 2, y + a.h / 2));
        label(0, &|_| (x + a.w / 2, y + self.px(16)));
        label(1, &|w| (right - w / 2 - self.px(6), y + a.h / 2));
        let half = (angle / 2.0).to_radians();
        // Beside the arc, and never lower than the bottom edge allows.
        label(3, &|_| (x + self.px(62) + (half.cos() * 8.0) as i32, end - (self.px(16)).max((half.sin() * self.px(62) as f64) as i32)));
        hits
    }

    fn draw_strip(&mut self, c: &Canvas, u: Unit) {
        let r = self.strip;
        let (pad, gap, tall, mid) = (self.v(K::ButtonPad), self.v(K::ButtonGap), self.v(K::ButtonH), (r.top + r.bottom) / 2);
        let (q, round) = (self.v(K::RoundButton), self.v(K::RoundPopup));
        c.round(r, round, self.c(K::CPopup));
        c.outline(r, round, self.v(K::Border), self.c(K::CBorder));
        let mut hits = Vec::new();
        // Buttons fill the strip from its right end; each call returns where the next one ends.
        let mut button = |right: i32, s: &str, act: Act, picked: bool| {
            let b = RECT { left: right - self.button_width(s), top: mid - tall / 2, right, bottom: mid - tall / 2 + tall };
            c.round(b, q, self.c(if picked { K::CButtonOn } else if self.hover == Some(act) { K::CButtonHover } else { K::CButton }));
            c.text(NORMAL, s, RECT { left: b.left + pad, right: b.right + 2, ..b }, self.c(K::CText));
            hits.push((b, act));
            b.left - gap
        };
        let (left, right) = (r.left + pad * 3 / 2, r.right - pad);
        if self.card.is_some() {
            let right = button(right, "Save", Act::Save, true);
            let right = button(right, "Cancel", Act::Cancel, false);
            let line = c.height(NORMAL);
            for (s, at) in [(CARD_HELP[0], mid - line / 2), (CARD_HELP[1], mid + line / 2)] {
                c.text(NORMAL, s, RECT { left, top: at, right, bottom: at }, self.c(K::CText));
            }
        } else {
            let x = RECT { left: right - tall, top: mid - tall / 2, right, bottom: mid - tall / 2 + tall };
            let mut next = button(x.left - gap, MATCH, Act::Card, self.checked);
            next = button(next, AUTO, Act::Auto, !self.checked) - pad / 2;
            for v in Unit::ALL.into_iter().rev() { next = button(next, v.name(), Act::Unit(v), v == u) }
            if self.hover == Some(Act::Close) { c.round(x, q, self.c(K::CHover)) }
            let art = self.v(K::IconPopup).min(tall);
            c.icon(I_CLOSE, (x.left + x.right - art) / 2, mid - art / 2, art, self.c(K::CIcon));
            hits.push((x, Act::Close));
            let (name_h, value_h, wide) = (c.height(SMALL), c.height(BOLD), self.column());
            for (n, name) in ["Width", "Length", "Diagonal", "Angle"].into_iter().enumerate() {
                let l = left + n as i32 * wide;
                let act = Act::Copy(n, true);
                let whole = RECT { left: l - pad / 2, top: mid - (name_h + value_h) / 2 - self.px(1), right: l + wide - pad / 2 - 1, bottom: mid + (name_h + value_h) / 2 + self.px(1) };
                if self.hover == Some(act) { c.round(whole, q, self.c(K::CHover)) }
                for (font, s, at, ink) in [(SMALL, name, mid - value_h / 2, K::CLabel), (BOLD, self.shown(act).as_str(), mid + name_h / 2, K::CText)] {
                    c.text(font, s, RECT { left: l, top: at, right: l + wide, bottom: at }, self.c(ink));
                }
                hits.push((whole, act));
            }
        }
        self.hits = hits;
    }
}

fn pointer() -> POINT {
    let mut p = POINT::default();
    unsafe { let _ = GetCursorPos(&mut p); }
    p
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    match msg {
        WM_LBUTTONDOWN => {
            // Windows marks a click that came from a finger or pen. Pressing paper or a card flat against a touch
            // screen must not move the rectangle under it; the strip and the edges still work by touch.
            let touch = unsafe { GetMessageExtraInfo() }.0 as u32 & 0xFFFF_FF00 == 0xFF51_5700;
            if touch && ruler(|r| r.on_paper(x, y)) == Some(true) { return LRESULT(0) }
            unsafe { SetCapture(hwnd); }
            ruler(|r| r.grab = Some((r.spot(x, y), pointer(), r.area)));
        }
        WM_MOUSEMOVE => { ruler(|r| match r.grab {
            // A number copies on a click, but dragging from it moves the ruler like anywhere else.
            Some((Spot::Button(Act::Copy(..)), from, area)) => {
                let p = pointer();
                if (p.x - from.x).abs().max((p.y - from.y).abs()) > r.px(4) {
                    (r.grab, r.hover) = (Some((Spot::Edge(0), from, area)), None);
                    r.change(0, area, p.x - from.x, p.y - from.y);
                }
            }
            Some((Spot::Edge(held), from, area)) => {
                let p = pointer();
                r.change(held, area, p.x - from.x, p.y - from.y);
            }
            Some(_) => {}
            None => {
                let h = match r.spot(x, y) { Spot::Button(a) => Some(a), _ => None };
                if h != r.hover {
                    r.hover = h;
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&mut t); }
                    r.draw();
                }
            }
        }); }
        crate::WM_MOUSELEAVE => { ruler(|r| if r.hover.take().is_some() { r.draw() }); }
        WM_LBUTTONUP => {
            let act = ruler(|r| match r.grab.take()? {
                (Spot::Button(a), ..) => (r.spot(x, y) == Spot::Button(a)).then_some(a),
                _ => {
                    // Another screen has its own scale. Not while matching a card, which belongs to one screen.
                    let m = r.monitor();
                    if screen(m).0 != r.screen.0 && r.card.is_none() { r.look(m); r.draw(); }
                    None
                }
            }).flatten();
            unsafe { let _ = ReleaseCapture(); }
            match act {
                Some(Act::Close) => close(),
                // The clipboard is used with the ruler free, because Windows may send messages meanwhile.
                Some(a @ Act::Copy(n, _)) => if let Some(s) = ruler(|r| r.value(n)) {
                    let done = crate::drag::copy(hwnd, &[crate::store::Thing::Text(s)]).is_ok();
                    ruler(|r| { r.said = Some((a, if done { "Copied" } else { "Not copied" })); r.draw() });
                    unsafe { SetTimer(Some(hwnd), 1, 1200, None); }
                },
                Some(a) => { ruler(|r| r.act(a)); }
                None => {}
            }
        }
        WM_TIMER => {
            unsafe { let _ = KillTimer(Some(hwnd), wp.0); }
            ruler(|r| if r.said.take().is_some() { r.draw() });
        }
        WM_CAPTURECHANGED => { ruler(|r| r.grab = None); }
        WM_KEYDOWN => {
            let grow = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let (dx, dy) = match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => {
                    if ruler(|r| r.card.is_some()) == Some(true) { ruler(|r| r.act(Act::Cancel)); } else { close() }
                    return LRESULT(0);
                }
                VK_RETURN => { ruler(|r| if r.card.is_some() { r.act(Act::Save) }); return LRESULT(0) }
                VK_LEFT => (-1, 0), VK_RIGHT => (1, 0), VK_UP => (0, -1), VK_DOWN => (0, 1),
                _ => return LRESULT(0),
            };
            // One pixel at a time: arrows move it, and with Shift they change its size.
            ruler(|r| if r.grab.is_none() {
                let held = if !grow { 0 } else if dx != 0 { RIGHT } else { BOTTOM };
                r.change(held, r.area, dx, dy);
            });
        }
        WM_SETCURSOR if lp.0 as u32 & 0xffff == HTCLIENT => {
            let mut p = pointer();
            unsafe { let _ = ScreenToClient(hwnd, &mut p); }
            let shape = match ruler(|r| r.spot(p.x, p.y)) {
                Some(Spot::Button(Act::Copy(..))) => IDC_HAND,
                Some(Spot::Edge(0)) => IDC_SIZEALL,
                Some(Spot::Edge(LEFT | RIGHT)) => IDC_SIZEWE,
                Some(Spot::Edge(TOP | BOTTOM)) => IDC_SIZENS,
                Some(Spot::Edge(e)) => if e == LEFT | TOP || e == RIGHT | BOTTOM { IDC_SIZENWSE } else { IDC_SIZENESW },
                _ => IDC_ARROW,
            };
            unsafe { if let Ok(c) = LoadCursorW(None, shape) { SetCursor(Some(c)); } }
            return LRESULT(1);
        }
        // The screen changed size, so every place on it is out of date.
        WM_DISPLAYCHANGE => close(),
        WM_DESTROY => { RULER.with(|o| if let Ok(mut o) = o.try_borrow_mut() {
            if let Some(mut r) = o.take() {
                let a = r.card.unwrap_or(r.area);
                r.saved.size = (a.w as f64 / r.scale, a.h as f64 / r.scale);
                r.keep();
            }
        }); }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
