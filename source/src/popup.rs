//! The Shelf, the settings window, and the pages that open from the dock's readings. Only one is open at a time. It is created when opened
//! and everything it used is released when it closes.
use crate::config::{kind, Config, Id, Side};
use crate::draw::Canvas;
use crate::store::Thing;
use crate::read::Past;
use crate::{choose, drag, icon, rate, with, App, HOT, HOVER, LINE, ON, TEXT, WM_MOUSELEAVE};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleGetClipboard, RevokeDragDrop};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FACE: u32 = 0x26292F;
const RULE: u32 = 0x3B4049;
const DIM: u32 = 0xB6BEC9;
const BUTTON: u32 = 0x3A3D43;
const BUTTON_HOVER: u32 = 0x4A4E55;
const PICKED: u32 = 0x2F6DA3;

const I_CLOSE: &str = "6 6 18 18;18 6 6 18";
const I_CHECK: &str = "5 12.5 10 17.5 19 7";
const I_LESS: &str = "6 14 12 8 18 14";
const I_MORE: &str = "6 10 12 16 18 10";
const I_MINUS: &str = "6 12 18 12";
const I_PLUS: &str = "6 12 18 12;12 6 12 18";
const I_APP: &str = "4 5 20 5 20 19 4 19 4 5;4 9 20 9";
const I_FILE: &str = "6 3 14 3 18 7 18 21 6 21 6 3;14 3 14 7 18 7";
const I_WORDS: &str = "5 6 19 6;5 10 19 10;5 14 14 14;5 18 11 18";
const I_LINK: &str = "10 14 13 15 16 14 19 11 20 8 18 5 15 4 13 5 12 6;14 10 11 9 8 10 5 13 4 16 6 19 9 20 11 19 12 18";

/// Font places in the window's canvas.
const SMALL: usize = 0;
const NORMAL: usize = 1;
const TITLE: usize = 2;
const HEAD: usize = 3;

#[derive(Clone, Copy, PartialEq)]
pub enum View { Shelf, Settings, Page(Id) }

/// Everything in these windows that can be clicked.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Close,
    Every(u32), Fahrenheit(bool), Pause, Animate, Reset,
    On(Id), Part(Id, u8), OtherSide(Id), Shift(Id, isize), Step(Id, usize, i8), Warn(i32),
    /// The button at the foot of a page.
    Foot(Id),
    Copy, Remove, Tile(usize), Tick(usize), Gone(usize),
}

pub struct Popup {
    hwnd: HWND,
    view: View,
    canvas: Canvas,
    hits: Vec<(RECT, Act)>,
    /// Where the graph is, and how far across it the pointer is.
    plot: RECT,
    point: Option<i32>,
    /// Shelf tiles, measured from the top of the scrolled content.
    tiles: Vec<RECT>,
    scroll: i32,
    /// Height of the scrolled content, and the strip of the window that shows it.
    tall: i32,
    body: (i32, i32),
    hover: Option<Act>,
    press: Option<(Option<Act>, i32, i32)>,
    /// A selection box being drawn, and what was selected before it started.
    boxing: Option<(RECT, Vec<bool>)>,
}

pub fn register(module: HINSTANCE, cursor: HCURSOR) {
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: w!("LightDockWindow"), hCursor: cursor, ..Default::default() };
    unsafe { RegisterClassW(&class); }
}

pub fn close() {
    if let Some(h) = with(|a| a.popup.as_ref().map(|p| p.hwnd)).flatten() {
        unsafe { let _ = DestroyWindow(h); }
    }
}

/// Opens a window, or closes it if it is the one already open.
pub fn open(view: View) {
    let was = with(|a| a.popup.as_ref().map(|p| p.view)).flatten();
    close();
    if was == Some(view) {
        return;
    }
    let Some((bar, dpi)) = with(|a| (a.hwnd, a.dpi)) else { return };
    let px = |v: i32| (v * dpi as i32 + 48) / 96;
    unsafe {
        let mut top = RECT::default();
        let _ = GetWindowRect(bar, &mut top);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY), &mut m);
        let (w, h) = match view { View::Shelf => (760, 500), View::Settings => (800, 640), View::Page(_) => (590, 760) };
        let w = px(w).min(top.right - top.left - px(20));
        let y = top.bottom + px(8);
        let mut h = px(h).min(m.rcMonitor.bottom - y - px(60)).max(px(200));
        let x = match view { View::Shelf => (top.left + top.right - w) / 2, _ => top.right - w - px(10) };
        let Ok(module) = GetModuleHandleW(None) else { return };
        let title = match view { View::Shelf => w!("Shelf"), View::Settings => w!("Dock settings"), View::Page(_) => w!("Dock page") };
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("LightDockWindow"), title, WS_POPUP, x, y, w, h, None, None, Some(module.into()), None) else { return };
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as *const _, 4);
        let canvas = |h| Canvas::new(w, h, dpi, &[(13, 400), (14, 400), (18, 600), (14, 600)]);
        let Some(first) = canvas(h) else {
            let _ = DestroyWindow(hwnd);
            return;
        };
        with(|a| {
            a.popup = Some(Popup { hwnd, view, canvas: first, plot: RECT::default(), point: None, hits: Vec::new(), tiles: Vec::new(), scroll: 0, tall: 0, body: (0, 0), hover: None, press: None, boxing: None });
            a.update();
            a.draw_popup();
            // A page is only as tall as what it holds.
            if let (View::Page(_), Some(p)) = (view, &mut a.popup) {
                let fits = p.tall + p.body.0 + (h - p.body.1);
                if fits < h {
                    if let Some(c) = canvas(fits) { (p.canvas, h) = (c, fits) }
                    a.draw_popup();
                }
            }
        });
        let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        if view == View::Shelf {
            let _ = drag::accept(hwnd, WindowDrops);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// The whole Shelf window takes drops.
struct WindowDrops;

impl drag::Drops for WindowDrops {
    fn over(&self, _: i32, _: i32) -> bool { with(|a| !a.sending).unwrap_or(false) }
    fn leave(&self) {}
    fn take(&self, things: Vec<Thing>) { with(|a| a.keep(things)); }
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

fn inside(r: &RECT, x: i32, y: i32) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

/// Drawing helpers for one pass. Each control also records where it can be clicked.
struct Pen<'a> { p: &'a mut Popup, dpi: i32 }

impl Pen<'_> {
    fn px(&self, v: i32) -> i32 { (v * self.dpi + 48) / 96 }

    fn hit(&mut self, r: RECT, act: Act) {
        // Content scrolled out of sight can't be clicked through the header or footer.
        let fixed = matches!(act, Act::Close | Act::Reset | Act::Foot(_) | Act::Copy | Act::Remove);
        let r = if fixed { r } else { RECT { top: r.top.max(self.p.body.0), bottom: r.bottom.min(self.p.body.1), ..r } };
        if r.top < r.bottom { self.p.hits.push((r, act)) }
    }

    fn tick(&mut self, x: i32, mid: i32, on: bool) {
        let s = self.px(16);
        let r = rect(x, mid - s / 2, s, s);
        if on {
            self.p.canvas.round(r, self.px(3), ON);
            self.p.canvas.icon(I_CHECK, r.left, r.top, s, 0x14171C);
        } else {
            self.p.canvas.round(r, self.px(3), 0x1D2025);
            self.p.canvas.outline(r, self.px(3), 1, 0x9AA3B0);
        }
    }

    /// A checkbox with its label. Returns where the next thing can start.
    fn check(&mut self, x: i32, mid: i32, label: &str, on: bool, act: Act) -> i32 {
        let w = self.px(24) + self.p.canvas.width(NORMAL, label);
        let half = self.px(16);
        if self.p.hover == Some(act) { self.p.canvas.round(RECT { left: x - self.px(6), top: mid - half + 2, right: x + w + self.px(6), bottom: mid + half - 2 }, self.px(4), HOVER) }
        self.tick(x, mid, on);
        self.p.canvas.text(NORMAL, label, RECT { left: x + self.px(24), top: mid - half, right: x + w + 2, bottom: mid + half }, TEXT);
        self.hit(RECT { left: x - self.px(6), top: mid - half, right: x + w + self.px(6), bottom: mid + half }, act);
        x + w + self.px(22)
    }

    fn button(&mut self, r: RECT, label: &str, picked: bool, able: bool, act: Act) {
        let fill = if picked { PICKED } else if able && self.p.hover == Some(act) { BUTTON_HOVER } else { BUTTON };
        self.p.canvas.round(r, self.px(5), fill);
        let w = self.p.canvas.width(NORMAL, label);
        self.p.canvas.text(NORMAL, label, RECT { left: r.left + ((r.right - r.left - w) / 2).max(0), right: r.right + 2, ..r }, if able { TEXT } else { 0x7D8490 });
        if able { self.hit(r, act) }
    }

    fn glyph(&mut self, art: &str, r: RECT, able: bool, act: Act) {
        let s = self.px(16);
        if able && self.p.hover == Some(act) { self.p.canvas.round(r, self.px(5), BUTTON_HOVER) }
        self.p.canvas.icon(art, (r.left + r.right - s) / 2, (r.top + r.bottom - s) / 2, s, if able { LINE } else { 0x565C66 });
        if able { self.hit(r, act) }
    }

    /// A name, then buttons of which one is picked.
    fn choice(&mut self, mut x: i32, mid: i32, name: &str, all: &[(&str, bool, Act)]) -> i32 {
        self.p.canvas.text(NORMAL, name, rect(x, mid - self.px(16), self.px(240), self.px(32)), DIM);
        x += self.p.canvas.width(NORMAL, name) + self.px(10);
        for (label, on, act) in all {
            let wide = self.p.canvas.width(NORMAL, label) + self.px(20);
            self.button(rect(x, mid - self.px(15), wide, self.px(30)), label, *on, true, *act);
            x += wide + self.px(4);
        }
        x + self.px(24)
    }

    /// Header and footer, drawn last so scrolled content slides under them.
    fn frame(&mut self, title: &str, note: &str, foot: &str) {
        let (w, h) = (self.p.canvas.w, self.p.canvas.h);
        let (top, end) = self.p.body;
        let c = &self.p.canvas;
        c.fill(rect(0, 0, w, top), FACE);
        c.fill(rect(0, end, w, h - end), FACE);
        c.fill(rect(0, top - 1, w, 1), RULE);
        c.fill(rect(0, end, w, 1), RULE);
        c.text(TITLE, title, rect(self.px(20), 0, w / 2, top), TEXT);
        let n = c.width(NORMAL, note);
        c.text(NORMAL, note, rect(w - self.px(64) - n, 0, n + 2, top), DIM);
        c.text(SMALL, foot, RECT { left: self.px(20), top: end, right: w - self.px(200), bottom: h }, DIM);
        let r = rect(w - self.px(48), (top - self.px(40)) / 2, self.px(40), self.px(40));
        self.glyph(I_CLOSE, r, true, Act::Close);
        let view = end - top;
        if self.p.tall > view {
            let long = (view * view / self.p.tall).max(self.px(24));
            let at = top + (view - long) * self.p.scroll / (self.p.tall - view);
            self.p.canvas.round(rect(w - self.px(8), at + 2, self.px(4), long - 4), self.px(2), 0x6B727D);
        }
        self.p.canvas.outline(rect(0, 0, w, h), self.px(8), 1, 0x4A4F59);
    }

    fn settings(&mut self, cfg: &Config) {
        let w = self.p.canvas.w;
        let left = self.px(20);
        let start = self.p.body.0 - self.p.scroll;
        let mut mid = start + self.px(30);
        let choice = |pen: &mut Self, x: i32, name: &str, all: &[(&str, bool, Act)]| pen.choice(x, mid, name, all);
        let e = cfg.every;
        let x = choice(self, left, "Update every", &[("1 s", e == 1, Act::Every(1)), ("2 s", e == 2, Act::Every(2)), ("5 s", e == 5, Act::Every(5)), ("10 s", e == 10, Act::Every(10))]);
        choice(self, x, "Temperatures in", &[("°C", !cfg.fahrenheit, Act::Fahrenheit(false)), ("°F", cfg.fahrenheit, Act::Fahrenheit(true))]);
        mid += self.px(38);
        let x = self.check(left, mid, "Pause while an app is full screen", cfg.pause, Act::Pause);
        self.check(x, mid, "Animations", cfg.animate, Act::Animate);
        mid += self.px(20);
        for (name, side) in [("Left side", Side::Left), ("Middle", Side::Middle), ("Right side", Side::Right)] {
            if !cfg.list.iter().any(|s| s.side == side) { continue }
            self.p.canvas.text(SMALL, name, rect(left, mid + self.px(8), w, self.px(26)), DIM);
            mid += self.px(52);
            for s in cfg.list.iter().filter(|s| s.side == side) {
                let k = kind(s.id);
                self.tick(left, mid, s.on);
                let ink = if s.on { TEXT } else { 0x8A919C };
                self.p.canvas.icon(icon(s.id), left + self.px(28), mid - self.px(9), self.px(18), ink);
                self.p.canvas.text(NORMAL, k.name, rect(left + self.px(56), mid - self.px(16), self.px(130), self.px(32)), ink);
                self.hit(rect(left - self.px(6), mid - self.px(18), self.px(180), self.px(36)), Act::On(s.id));
                let mut x = left + self.px(190);
                for (n, part) in k.parts.iter().enumerate() {
                    x = self.check(x, mid, part, s.has(1 << n), Act::Part(s.id, 1 << n));
                }
                for (n, (name, least, most, _)) in k.steps.iter().enumerate() {
                    let (v, b) = (s.steps[n], self.px(28));
                    let wide = self.p.canvas.width(NORMAL, name);
                    self.p.canvas.text(NORMAL, name, rect(x, mid - self.px(16), wide + 2, self.px(32)), TEXT);
                    x += wide + self.px(6);
                    self.glyph(I_MINUS, rect(x, mid - b / 2, b, b), v > *least, Act::Step(s.id, n, -1));
                    let t = v.to_string();
                    self.p.canvas.text(NORMAL, &t, rect(x + b + (self.px(16) - self.p.canvas.width(NORMAL, &t)) / 2, mid - self.px(16), self.px(20), self.px(32)), TEXT);
                    self.glyph(I_PLUS, rect(x + b + self.px(16), mid - b / 2, b, b), v < *most, Act::Step(s.id, n, 1));
                    x += b * 2 + self.px(36);
                }
                if side != Side::Middle {
                    let (b, half) = (self.px(32), self.px(16));
                    let right = w - self.px(20);
                    self.glyph(I_MORE, rect(right - b, mid - half, b, b), cfg.can_shift(s.id, 1), Act::Shift(s.id, 1));
                    self.glyph(I_LESS, rect(right - b * 2, mid - half, b, b), cfg.can_shift(s.id, -1), Act::Shift(s.id, -1));
                    let label = if side == Side::Left { "Move right" } else { "Move left" };
                    self.button(rect(right - b * 2 - self.px(96), mid - self.px(15), self.px(90), self.px(30)), label, false, true, Act::OtherSide(s.id));
                }
                mid += self.px(38);
            }
            mid -= self.px(20);
        }
        self.p.tall = mid + self.px(20) - start;
        self.frame("Dock settings", "", "Right-click an item on the dock to hide it quickly.");
        let (h, end) = (self.p.canvas.h, self.p.body.1);
        self.button(rect(w - self.px(152), (end + h - self.px(32)) / 2, self.px(136), self.px(32)), "Restore defaults", false, true, Act::Reset);
    }

    fn shelf(&mut self, shelf: &crate::store::Shelf) {
        let w = self.p.canvas.w;
        let (pad, gap, least, high) = (self.px(20), self.px(14), self.px(124), self.px(128));
        let across = ((w - pad * 2 + gap) / (least + gap)).max(1);
        let wide = (w - pad * 2 + gap) / across - gap;
        let origin = self.p.body.0 - self.p.scroll;
        self.p.tiles = (0..shelf.list.len() as i32).map(|n| rect(pad + n % across * (wide + gap), pad + n / across * (high + gap), wide, high)).collect();
        self.p.tall = self.p.tiles.last().map_or(0, |r| r.bottom + pad);
        for (n, e) in shelf.list.iter().enumerate() {
            let mut r = self.p.tiles[n];
            r.top += origin;
            r.bottom += origin;
            if r.bottom < self.p.body.0 || r.top > self.p.body.1 { continue }
            let over = matches!(self.p.hover, Some(Act::Tile(i) | Act::Tick(i) | Act::Gone(i)) if i == n);
            self.p.canvas.round(r, self.px(6), if e.on { 0x2C5478 } else if over { 0x3E444D } else { 0x343941 });
            if e.on { self.p.canvas.outline(r, self.px(6), self.px(2) - 1, ON) }
            self.hit(r, Act::Tile(n));
            self.tick(r.left + self.px(12), r.top + self.px(20), e.on);
            self.hit(rect(r.left + self.px(4), r.top + self.px(4), self.px(32), self.px(32)), Act::Tick(n));
            let art = match &e.thing { Thing::File(_) => I_FILE, t if t.is_link() => I_LINK, _ => I_WORDS };
            self.p.canvas.icon(art, r.left + self.px(12), r.top + self.px(48), self.px(24), LINE);
            let line = |y: i32| RECT { left: r.left + self.px(12), top: r.top + y, right: r.right - self.px(10), bottom: r.top + y + self.px(20) };
            self.p.canvas.text(NORMAL, e.thing.name(), line(self.px(80)), TEXT);
            self.p.canvas.text(SMALL, &e.thing.note(), line(self.px(99)), 0xC3CAD5);
            self.glyph(I_CLOSE, rect(r.right - self.px(36), r.top + self.px(4), self.px(32), self.px(32)), true, Act::Gone(n));
        }
        if shelf.list.is_empty() {
            let s = "Nothing here yet. Drag files or text onto the Shelf.";
            let n = self.p.canvas.width(NORMAL, s);
            self.p.canvas.text(NORMAL, s, rect((w - n) / 2, self.p.body.0 + self.px(40), n + 2, self.px(30)), 0xC3CAD5);
        }
        if let Some((b, _)) = &self.p.boxing {
            let b = RECT { top: b.top + origin, bottom: b.bottom + origin, ..*b };
            self.p.canvas.outline(b, 0, 1, ON);
        }
        let (n, k) = (shelf.list.len(), shelf.selected());
        let note = if k > 0 { format!("{k} of {n} selected") } else if n == 1 { "1 item".into() } else { format!("{n} items") };
        self.frame("Shelf", &note, "Ctrl or Shift click, drag a box, or press Ctrl+A. Right-click an item for its menu.");
        let y = (self.p.body.1 + self.p.canvas.h - self.px(32)) / 2;
        self.button(rect(w - self.px(180), y, self.px(76), self.px(32)), "Copy", false, k > 0, Act::Copy);
        self.button(rect(w - self.px(98), y, self.px(82), self.px(32)), "Remove", false, k > 0, Act::Remove);
    }
}

/// One line of a page's list: icon, name, a note under it, the value, and whether the value is too hot.
struct Row { icon: &'static str, name: String, note: String, value: String, hot: bool, dock: Option<(Id, u8, bool)> }

fn size(bytes: u64) -> String {
    match bytes {
        0..=1_048_575 => format!("{} KB", bytes >> 10),
        ..=1_073_741_823 => format!("{:.1} MB", bytes as f64 / 1048576.0),
        _ => format!("{:.1} GB", bytes as f64 / 1073741824.0),
    }
}

/// The next round number (1, 2 or 5 and noughts) that the highest value fits under.
fn ceiling(bits: f32) -> f32 {
    let mut top = 100_000.0;
    for k in [2.0, 2.5, 2.0].into_iter().cycle() {
        if top >= bits || top > 1e12 { break }
        top *= k;
    }
    top
}

fn ago(s: usize) -> String { if s < 120 { format!("{s} s ago") } else { format!("{} min ago", (s + 30) / 60) } }

impl Pen<'_> {
    fn heading(&mut self, y: &mut i32, s: &str) {
        self.p.canvas.text(HEAD, s, rect(self.px(20), *y, self.p.canvas.w, self.px(30)), TEXT);
        *y += self.px(32);
    }

    fn rows(&mut self, y: &mut i32, rows: &[Row]) {
        let (left, right, high) = (self.px(20), self.p.canvas.w - self.px(20), self.px(46));
        for r in rows {
            let (c, x) = (&self.p.canvas, left + self.px(30));
            c.icon(r.icon, left, *y + self.px(13), self.px(19), LINE);
            c.text(NORMAL, &r.name, RECT { left: x, top: *y + self.px(4), right: right - self.px(200), bottom: *y + self.px(24) }, TEXT);
            c.text(SMALL, &r.note, RECT { left: x, top: *y + self.px(23), right: right - self.px(200), bottom: *y + self.px(42) }, DIM);
            let wide = c.width(NORMAL, &r.value);
            c.text(NORMAL, &r.value, rect(right - wide, *y, wide + 2, high), if r.hot { HOT } else { TEXT });
            if let Some((id, bit, on)) = r.dock {
                self.check(right - self.px(180), *y + high / 2, "On dock", on, Act::Part(id, bit));
            }
            *y += high;
        }
    }

    fn facts(&mut self, y: &mut i32, all: &[(&str, String)]) {
        let (left, wide) = (self.px(20), (self.p.canvas.w - self.px(40)) / 4);
        for (n, (name, value)) in all.iter().enumerate() {
            let (x, y) = (left + (n as i32 % 4) * wide, *y + (n as i32 / 4) * self.px(52));
            self.p.canvas.text(SMALL, name, rect(x, y, wide - self.px(8), self.px(20)), DIM);
            self.p.canvas.text(HEAD, value, rect(x, y + self.px(20), wide - self.px(8), self.px(24)), TEXT);
        }
        *y += (all.len() as i32 + 3) / 4 * self.px(52) + self.px(8);
    }

    /// `step` is the time between readings in seconds, and `say` writes a value out.
    fn graph(&mut self, y: &mut i32, name: &str, past: &Past, top: f32, step: usize, say: impl Fn(f32) -> String) {
        let r = rect(self.px(20), *y + self.px(24), self.p.canvas.w - self.px(40), self.px(110));
        self.p.plot = r;
        let (c, v) = (&self.p.canvas, past.list());
        let last = Past::LEN - 1;
        // The newest reading is always at the right edge.
        let value = |n: usize| v.get((n + v.len()).checked_sub(Past::LEN)?).copied();
        let high = say(top);
        c.text(SMALL, name, rect(r.left, *y, self.px(200), self.px(22)), DIM);
        let n = c.width(SMALL, &high);
        c.text(SMALL, &high, rect(r.right - n, *y, n + 2, self.px(22)), DIM);
        for y in [r.top, (r.top + r.bottom) / 2, r.bottom - 1] { c.fill(rect(r.left, y, r.right - r.left, 1), RULE) }
        if v.len() > 1 { c.graph(r, self.px(2) as f32, ON, |x| {
            let p = x.clamp(0.0, 1.0) * last as f32;
            let (a, b) = (value(p as usize)?, value((p as usize + 1).min(last))?);
            Some(((a + (b - a) * p.fract()) / top).clamp(0.0, 1.0))
        }) }
        if v.len() < 2 {
            let s = "The graph starts at the second reading";
            let n = c.width(SMALL, s);
            c.text(SMALL, s, rect((r.left + r.right - n) / 2, r.top, n + 2, (r.bottom - r.top) / 2), DIM);
        }
        let foot = r.bottom + self.px(2);
        let near = self.p.point.map(|x| (((x - r.left) * last as i32 + (r.right - r.left) / 2) / (r.right - r.left).max(1)).clamp(0, last as i32) as usize);
        match near.and_then(|n| Some((n, value(n)?))) {
            Some((n, v)) => {
                let x = r.left + (r.right - r.left - 1) * n as i32 / last as i32;
                c.fill(rect(x, r.top, 1, r.bottom - r.top), DIM);
                let at = r.bottom - 1 - ((r.bottom - r.top - 2) as f32 * (v / top).clamp(0.0, 1.0)) as i32;
                let dot = self.px(4);
                c.round(rect(x - dot, at - dot, dot * 2 + 1, dot * 2 + 1), dot, ON);
                let s = format!("{}, {}", say(v), if n == last { "now".into() } else { ago((last - n) * step) });
                let wide = c.width(SMALL, &s);
                c.text(SMALL, &s, rect((x - wide / 2).clamp(r.left, r.right - wide), foot, wide + 2, self.px(20)), TEXT);
            }
            None => {
                c.text(SMALL, &ago(last * step), rect(r.left, foot, self.px(120), self.px(20)), DIM);
                let n = c.width(SMALL, "Now");
                c.text(SMALL, "Now", rect(r.right - n, foot, n + 2, self.px(20)), DIM);
            }
        }
        *y = foot + self.px(32);
    }

    fn page(&mut self, id: Id, a: &App) {
        let (n, past, d, every) = (&a.reader.now, &a.reader.past, &a.detail, a.cfg.every as usize);
        let shown = |id: Id, bit: u8| a.cfg.list.iter().any(|s| s.id == id && s.has(bit));
        let start = self.p.body.0 - self.p.scroll;
        let mut y = start + self.px(14);
        let percent = |v: f32| format!("{v:.0}%");
        let or = |v: Option<u32>| v.map_or("No reading".into(), |v| format!("{v}%"));
        let temp = |icon, name: &str, note: &str, t: Option<i32>, dock| Row {
            icon, name: name.into(), note: note.into(), value: t.map_or("No reading".into(), |t| a.degrees(t)), hot: a.hot(t), dock: t.and(dock),
        };
        let cpu = || temp(icon(Id::Cpu), "CPU", "From the ASUS driver", n.cpu_temp, Some((Id::Cpu, 4, shown(Id::Cpu, 4))));
        let gpu = || temp(icon(Id::Gpu), "Graphics", "From the graphics driver", n.gpu_temp, Some((Id::Gpu, 4, shown(Id::Gpu, 4))));
        let ssd = || temp(icon(Id::Ssd), "SSD", "From the SSD itself", n.ssd_temp, Some((Id::Ssd, 4, shown(Id::Ssd, 4))));
        let ram = || temp(icon(Id::Ram), "RAM", "Windows has no sensor for this", None, None);
        let cell = || temp(icon(Id::Battery), "Battery", "From the battery itself", d.battery.temp, None);
        let programs = |list: Vec<&crate::detail::Program>, value: &dyn Fn(&crate::detail::Program) -> String| list.into_iter().map(|p| Row {
            icon: I_APP, name: p.name.clone(), note: if p.count == 1 { "1 process".into() } else { format!("{} processes", p.count) }, value: value(p), hot: false, dock: None,
        }).collect::<Vec<_>>();
        let (mut title, mut note, mut button, mut able) = (kind(id).name, String::new(), "Open Task Manager", true);
        match id {
            Id::Cpu => {
                self.graph(&mut y, "Use", &past.cpu, 100.0, every, percent);
                let up = unsafe { GetTickCount64() } / 60_000;
                self.facts(&mut y, &[("Use", or(n.cpu)), ("Processes", d.processes.to_string()), ("Up time", format!("{} h {} min", up / 60, up % 60)), ("Fan", d.fan.map_or("No reading".into(), |f| format!("{f} rpm")))]);
                self.heading(&mut y, "Temperature");
                self.rows(&mut y, &[cpu()]);
                let list = programs(d.most_cpu(), &|p| format!("{:.1}%", p.cpu));
                y += self.px(8);
                self.heading(&mut y, "Using the most");
                self.rows(&mut y, &list);
                // Room for five, so the window doesn't need scrolling once they are known.
                y += self.px(46) * (5 - list.len() as i32);
            }
            Id::Ram => {
                let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
                unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
                self.graph(&mut y, "Use", &past.ram, 100.0, every, percent);
                self.facts(&mut y, &[("Use", or(Some(n.ram))), ("Used", size(n.ram_used)), ("Free", size(m.ullAvailPhys)), ("Total", size(m.ullTotalPhys))]);
                self.heading(&mut y, "Using the most");
                self.rows(&mut y, &programs(d.most_memory(), &|p| size(p.memory)));
                y += self.px(8);
                self.heading(&mut y, "Temperature");
                self.rows(&mut y, &[ram()]);
            }
            Id::Gpu => {
                self.graph(&mut y, "Use", &past.gpu, 100.0, every, percent);
                self.facts(&mut y, &[("Use", or(n.gpu)), ("Memory used", size(d.gpu_memory))]);
                self.heading(&mut y, "Temperature");
                self.rows(&mut y, &[Row { note: d.gpu_name.clone().unwrap_or_default(), ..gpu() }]);
            }
            Id::Ssd => {
                self.graph(&mut y, "Active time", &past.ssd, 100.0, every, percent);
                self.facts(&mut y, &[("Active", or(n.ssd)), ("Reading", size(n.ssd_read) + "/s"), ("Writing", size(n.ssd_write) + "/s"), ("Free on C:", d.free.map_or("No reading".into(), |f| size(f.0)))]);
                self.heading(&mut y, "Temperature");
                self.rows(&mut y, &[ssd()]);
            }
            Id::Battery => {
                self.graph(&mut y, "Charge", &past.battery, 100.0, 60, percent);
                let (p, plugged) = n.battery.unwrap_or_default();
                let status = match d.battery.milliwatts { Some(w) if w > 0 => "Charging", Some(w) if w < 0 && !plugged => "On battery", _ if plugged => "Plugged in", _ => "On battery" };
                let limit = match a.cfg.charge { 0 => "Not set here".into(), n => format!("{n}%") };
                let mut all = vec![("Charge", format!("{p}%")), ("Status", status.into()), ("Charge limit", limit), ("Health", or(d.battery.health))];
                if let Some(w) = d.battery.milliwatts.filter(|w| *w != 0) { all.push((if w > 0 { "Charging at" } else { "Using" }, format!("{:.1} W", w.abs() as f32 / 1000.0))) }
                if d.battery.cycles > 0 { all.push(("Charge cycles", d.battery.cycles.to_string())) }
                self.facts(&mut y, &all);
                self.heading(&mut y, "Temperature");
                self.rows(&mut y, &[cell()]);
                button = "Open battery settings";
            }
            Id::Up | Id::Down | Id::Net => {
                let (name, p) = if id == Id::Up { ("Sending", &past.up) } else { ("Receiving", &past.down) };
                if id != Id::Net { title = name }
                self.graph(&mut y, name, p, ceiling(p.list().iter().cloned().fold(0.0, f32::max)), every, |v| rate(v as u64));
                let s = &a.speed;
                let result = |v: Option<f32>, wait: bool| match v { Some(v) => format!("{v:.1} Mbps"), None if s.busy && wait => "Testing".into(), None if s.busy => "Next".into(), None if s.failed => "Test failed".into(), None => "Not tested".into() };
                self.facts(&mut y, &[("Receiving now", rate(n.down)), ("Sending now", rate(n.up)), ("Download speed", result(s.down, true)), ("Upload speed", result(s.up, s.down.is_some()))]);
                note = "A test uses up to about 50 MB with Cloudflare.".into();
                button = if s.busy { "Testing..." } else { "Run speed test" };
                able = !s.busy;
            }
            _ => {
                self.heading(&mut y, "Readings");
                let mut all = vec![cpu(), gpu(), ssd()];
                all.extend(d.zones.iter().map(|(z, t)| temp(icon(Id::Temps), "System", &format!("Windows temperature zone {z}"), Some(*t), None)));
                all.extend([ram(), cell()]);
                self.rows(&mut y, &all);
                y += self.px(8);
                self.heading(&mut y, "Temperature settings");
                let left = self.px(20);
                let (e, w, f) = (a.cfg.every, a.cfg.warn, a.cfg.fahrenheit);
                y += self.px(18);
                let x = self.choice(left, y, "Unit", &[("°C", !f, Act::Fahrenheit(false)), ("°F", f, Act::Fahrenheit(true))]);
                self.choice(x, y, "Update every", &[("1 s", e == 1, Act::Every(1)), ("2 s", e == 2, Act::Every(2)), ("5 s", e == 5, Act::Every(5)), ("10 s", e == 10, Act::Every(10))]);
                y += self.px(38);
                self.choice(left, y, "Turn icons orange at", &[("Never", w == 0, Act::Warn(0)), (&a.degrees(70), w == 70, Act::Warn(70)), (&a.degrees(85), w == 85, Act::Warn(85)), (&a.degrees(95), w == 95, Act::Warn(95))]);
                y += self.px(34);
                let high = shown(Id::Temps, 1);
                self.check(left, y, "Show the highest reading beside the thermometer", high, Act::Part(Id::Temps, 1));
                y += self.px(14);
                button = "Copy readings";
            }
        }
        self.p.tall = y + self.px(8) - start;
        self.frame(title, "", &note);
        let (w, h, end) = (self.p.canvas.w, self.p.canvas.h, self.p.body.1);
        let wide = self.p.canvas.width(NORMAL, button) + self.px(28);
        self.button(rect(w - self.px(16) - wide, (end + h - self.px(32)) / 2, wide, self.px(32)), button, false, able, Act::Foot(id));
    }
}

/// The button at the foot of a page. Opening another program sends messages, so the app must not be borrowed here.
fn foot(id: Id) {
    let run = |what| unsafe { ShellExecuteW(None, w!("open"), what, None, None, SW_SHOWNORMAL); };
    match id {
        Id::Battery => run(w!("ms-settings:powersleep")),
        Id::Up | Id::Down | Id::Net => { with(|a| a.test_speed()); }
        Id::Temps => { with(|a| {
            let n = &a.reader.now;
            let mut all = vec![("CPU".to_string(), n.cpu_temp), ("Graphics".into(), n.gpu_temp), ("SSD".into(), n.ssd_temp), ("Battery".into(), a.detail.battery.temp)];
            all.extend(a.detail.zones.iter().map(|(z, t)| (format!("System {z}"), Some(*t))));
            let s = all.into_iter().filter_map(|(name, t)| Some(format!("{name} {}", a.degrees(t?)))).collect::<Vec<_>>().join("\r\n");
            if s.is_empty() { a.say("No readings to copy".into()) } else { a.copy_text(&s, "Readings copied".into()) }
        }); }
        _ => run(w!("taskmgr.exe")),
    }
}

impl App {
    pub fn draw_popup(&mut self) {
        let Some(mut p) = self.popup.take() else { return };
        // A second pass runs only when the content got shorter and the scroll position no longer fits.
        for _ in 0..2 {
            p.body = (self.px(56), p.canvas.h - self.px(52));
            p.hits.clear();
            p.canvas.fill(rect(0, 0, p.canvas.w, p.canvas.h), FACE);
            let mut pen = Pen { p: &mut p, dpi: self.dpi as i32 };
            match pen.p.view { View::Shelf => pen.shelf(&self.shelf), View::Settings => pen.settings(&self.cfg), View::Page(id) => pen.page(id, self) }
            let most = (p.tall - (p.body.1 - p.body.0)).max(0);
            if p.scroll <= most { break }
            p.scroll = most;
        }
        unsafe { let _ = InvalidateRect(Some(p.hwnd), None, false); }
        self.popup = Some(p);
    }

    fn act(&mut self, act: Act, ctrl: bool, shift: bool) {
        match act {
            Act::Close => return,
            Act::Tile(n) if n < self.shelf.list.len() => self.shelf.click(n, ctrl, shift),
            Act::Tick(n) if n < self.shelf.list.len() => self.shelf.click(n, true, false),
            Act::Gone(n) if n < self.shelf.list.len() => { self.shelf.remove(n); return self.shelf_changed(); }
            Act::Remove => { self.shelf.remove_selected(); return self.shelf_changed(); }
            Act::Copy => { let t = self.shelf.chosen(); self.copy_things(&t); }
            Act::Tile(_) | Act::Tick(_) | Act::Gone(_) | Act::Foot(_) => {}
            _ => {
                match act {
                    Act::Every(n) => { self.cfg.every = n; self.timer(); }
                    Act::Fahrenheit(f) => self.cfg.fahrenheit = f,
                    Act::Pause => self.cfg.pause ^= true,
                    Act::Animate => self.cfg.animate ^= true,
                    Act::Reset => { self.cfg = Config::default(); self.timer(); }
                    Act::On(id) => self.cfg.slot(id).on ^= true,
                    Act::Part(id, bit) => self.cfg.slot(id).parts ^= bit,
                    Act::OtherSide(id) => self.cfg.other_side(id),
                    Act::Shift(id, step) => self.cfg.shift(id, step),
                    Act::Step(id, n, by) => self.cfg.slot(id).step(n, by),
                    Act::Warn(t) => self.cfg.warn = t,
                    _ => {}
                }
                self.changed();
            }
        }
        self.draw_popup();
    }

    fn copy_things(&mut self, t: &[Thing]) {
        if t.is_empty() { return }
        let done = drag::copy(self.hwnd, t).is_ok();
        self.say(match t.len() { _ if !done => "Copy failed".into(), 1 => "Copied".into(), n => format!("Copied {n} items") });
    }
}

impl Popup {
    pub fn view(&self) -> View { self.view }
    fn find(&self, x: i32, y: i32) -> Option<Act> {
        self.hits.iter().rev().find(|(r, _)| inside(r, x, y)).map(|h| h.1)
    }
}

fn key(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

fn moved(hwnd: HWND, x: i32, y: i32) {
    let send = with(|a| {
        let far = a.px(4);
        let mut p = a.popup.take()?;
        let mut send = None;
        let mut redraw = false;
        if let Some((act, x0, y0)) = p.press {
            if let Some((b, kept)) = &mut p.boxing {
                let y = y.clamp(p.body.0, p.body.1) - p.body.0 + p.scroll;
                let y0 = y0 - p.body.0 + p.scroll;
                *b = RECT { left: x.min(x0), top: y.min(y0), right: x.max(x0), bottom: y.max(y0) };
                for (n, (t, e)) in p.tiles.iter().zip(&mut a.shelf.list).enumerate() {
                    e.on = kept[n] || (t.left < b.right && t.right > b.left && t.top < b.bottom && t.bottom > b.top);
                }
                redraw = true;
            } else if let (Some(Act::Tile(n)), true) = (act, (x - x0).abs().max((y - y0).abs()) > far) {
                if a.shelf.list.get(n).is_some_and(|e| !e.on) { a.shelf.click(n, false, false) }
                p.press = None;
                a.sending = true;
                send = Some(a.shelf.chosen());
                redraw = true;
            }
        } else {
            let over = inside(&p.plot, x, y).then_some(x);
            if over != p.point {
                p.point = over;
                redraw = true;
            }
            let h = p.find(x, y);
            if h != p.hover {
                if p.hover.is_none() {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&mut t); }
                }
                p.hover = h;
                redraw = true;
            }
        }
        a.popup = Some(p);
        if redraw { a.draw_popup() }
        send
    }).flatten();
    if let Some(things) = send {
        unsafe { let _ = ReleaseCapture(); }
        drag::send(&things); // runs its own message loop until the drop
        with(|a| a.sending = false);
    }
}

fn tile_menu(hwnd: HWND, x: i32, y: i32) {
    let found = with(|a| match a.popup.as_ref()?.find(x, y)? {
        Act::Tile(n) | Act::Tick(n) | Act::Gone(n) => Some((n, a.shelf.list.get(n)?.clone(), a.shelf.selected())),
        _ => None,
    }).flatten();
    let Some((n, e, k)) = found else { return };
    let mut list = vec![(1, "Copy".to_string()), (2, "Remove".to_string())];
    if e.on && k > 1 { list.extend([(3, format!("Copy the {k} selected")), (4, format!("Remove the {k} selected"))]) }
    let pick = choose(hwnd, &list);
    with(|a| match pick {
        1 => a.copy_things(&[e.thing]),
        // The list can't have changed place under an open menu unless something was dropped; check anyway.
        2 if a.shelf.list.get(n).is_some_and(|now| now.thing == e.thing) => a.act(Act::Gone(n), false, false),
        3 => a.act(Act::Copy, false, false),
        4 => a.act(Act::Remove, false, false),
        _ => {}
    });
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(hwnd); }
            with(|a| {
                let Some(p) = &mut a.popup else { return };
                let act = p.find(x, y);
                p.press = Some((act, x, y));
                if act.is_none() && p.view == View::Shelf && (p.body.0..p.body.1).contains(&y) {
                    if !key(VK_CONTROL) { a.shelf.none() }
                    p.boxing = Some((RECT::default(), a.shelf.list.iter().map(|e| e.on).collect()));
                    a.draw_popup();
                }
            });
        }
        WM_MOUSEMOVE => moved(hwnd, x, y),
        WM_LBUTTONUP => {
            let act = with(|a| {
                let p = a.popup.as_mut()?;
                let act = p.press.take()?.0;
                if p.boxing.take().is_some() { a.draw_popup(); return None }
                act.filter(|act| p.find(x, y) == Some(*act))
            }).flatten();
            unsafe { let _ = ReleaseCapture(); }
            match act {
                Some(Act::Close) => close(),
                Some(Act::Foot(id)) => foot(id),
                Some(act) => { with(|a| a.act(act, key(VK_CONTROL), key(VK_SHIFT))); }
                None => {}
            }
        }
        WM_CAPTURECHANGED => { with(|a| if let Some(p) = &mut a.popup {
            p.press = None;
            if p.boxing.take().is_some() { a.draw_popup() }
        }); }
        WM_RBUTTONUP => tile_menu(hwnd, x, y),
        WM_MOUSELEAVE => { with(|a| { if let Some(p) = &mut a.popup { (p.hover, p.point) = (None, None) } a.draw_popup(); }); }
        WM_MOUSEWHEEL => { with(|a| {
            let step = -((wp.0 >> 16) as i16 as i32) * a.px(76) / 120;
            if let Some(p) = &mut a.popup { p.scroll = (p.scroll + step).max(0) }
            a.draw_popup();
        }); }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(wp.0 as u16);
            if k == VK_ESCAPE {
                close();
                return LRESULT(0);
            }
            let pasted = if k == VK_V && key(VK_CONTROL) { unsafe { OleGetClipboard() }.ok() } else { None };
            with(|a| {
                if a.popup.as_ref().is_none_or(|p| p.view != View::Shelf) { return }
                match k {
                    VK_A if key(VK_CONTROL) => { a.shelf.all(); a.draw_popup(); }
                    VK_C if key(VK_CONTROL) => a.act(Act::Copy, false, false),
                    VK_DELETE => a.act(Act::Remove, false, false),
                    _ => if let Some(d) = &pasted { a.keep(drag::unpack(d)) }
                }
            });
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            with(|a| if let Some(p) = &a.popup { let _ = BitBlt(dc, 0, 0, p.canvas.w, p.canvas.h, Some(p.canvas.dc), 0, 0, SRCCOPY); });
            let _ = EndPaint(hwnd, &ps);
        },
        WM_DESTROY => {
            unsafe { let _ = RevokeDragDrop(hwnd); }
            with(|a| { a.popup = None; a.shelf.none(); a.detail = Default::default(); });
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
