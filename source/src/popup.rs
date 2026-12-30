//! The Shelf, the settings window, and the pages that open from the dock's readings. Only one is open at a time. It is created when opened
//! and everything it used is released when it closes.
use crate::config::{kind, Config, Id, Side};
use crate::draw::{rect, Canvas};
use crate::editor;
use crate::layer::{self, Shadow};
use crate::looks::{Look, Win, K};
use crate::store::Thing;
use crate::read::Past;
use crate::menu::choose;
use crate::{drag, icon, rate, with, App, WM_MOUSELEAVE};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleGetClipboard, RevokeDragDrop};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const I_CLOSE: &str = "6 6 18 18;18 6 6 18";
pub const I_CHECK: &str = "5 12.5 10 17.5 19 7";
pub const I_LESS: &str = "6 14 12 8 18 14";
pub const I_MORE: &str = "6 10 12 16 18 10";
pub const I_MINUS: &str = "6 12 18 12";
pub const I_PLUS: &str = "6 12 18 12;12 6 12 18";
pub const I_APP: &str = "4 5 20 5 20 19 4 19 4 5;4 9 20 9";
pub const I_FILE: &str = "6 3 14 3 18 7 18 21 6 21 6 3;14 3 14 7 18 7";
pub const I_WORDS: &str = "5 6 19 6;5 10 19 10;5 14 14 14;5 18 11 18";
pub const I_LINK: &str = "10 14 13 15 16 14 19 11 20 8 18 5 15 4 13 5 12 6;14 10 11 9 8 10 5 13 4 16 6 19 9 20 11 19 12 18";

/// Font places in the window's canvas.
pub const SMALL: usize = 0;
pub const NORMAL: usize = 1;
pub const TITLE: usize = 2;
pub const HEAD: usize = 3;

#[derive(Clone, Copy, PartialEq)]
pub enum View { Shelf, Settings, Page(Id), Looks }

impl View {
    /// Which window's own values it uses. The Looks window always follows the shared ones.
    pub fn win(self) -> Option<Win> {
        match self { View::Shelf => Some(Win::Shelf), View::Settings => Some(Win::Settings), View::Page(_) => Some(Win::Pages), View::Looks => None }
    }
}

/// Everything in these windows that can be clicked.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Close, Looks, Edit(editor::Do),
    Every(u32), Fahrenheit(bool), Pause, Animate, Reset,
    On(Id), Part(Id, u8), OtherSide(Id), Shift(Id, isize), Step(Id, usize, i8), Warn(i32),
    /// The button at the foot of a page.
    Foot(Id),
    Copy, Remove, Tile(usize), Tick(usize), Gone(usize),
}

pub struct Popup {
    pub hwnd: HWND,
    view: View,
    pub canvas: Canvas,
    /// The values it is drawn with, and where it is on the screen.
    pub look: Look,
    place: RECT,
    shadow: Option<(RECT, Shadow)>,
    /// The sizes the fonts in `canvas` were made for.
    fonts: (String, [(i32, i32); 4]),
    hits: Vec<(RECT, Act)>,
    /// Where the graph is, and how far across it the pointer is.
    plot: RECT,
    point: Option<i32>,
    /// Shelf tiles, measured from the top of the scrolled content.
    tiles: Vec<RECT>,
    pub scroll: i32,
    /// Height of the scrolled content, and the strip of the window that shows it.
    pub tall: i32,
    pub body: (i32, i32),
    pub hover: Option<Act>,
    press: Option<(Option<Act>, i32, i32)>,
    /// A selection box being drawn, and what was selected before it started.
    boxing: Option<(RECT, Vec<bool>)>,
}

pub fn register(module: HINSTANCE, cursor: HCURSOR) {
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: w!("LightDockWindow"), hCursor: cursor, ..Default::default() };
    unsafe { RegisterClassW(&class); }
}

/// Closes the open window. The Looks window is separate and stays.
pub fn close() {
    if let Some(h) = with(|a| a.popup.as_ref().map(|p| p.hwnd)).flatten() {
        unsafe { let _ = DestroyWindow(h); }
    }
}

fn fonts(l: &Look) -> (String, [(i32, i32); 4]) {
    let (n, b) = (l.get(K::WeightNormal), l.get(K::WeightStrong));
    (l.font.clone(), [(l.get(K::TextLabel), n), (l.get(K::TextNormal), n), (l.get(K::TextTitle), b), (l.get(K::TextValue), b)])
}

/// Opens a window, or closes it if it is the one already open.
pub fn open(view: View) {
    let was = with(|a| if view == View::Looks { a.editor.as_ref().map(|e| e.p.view) } else { a.popup.as_ref().map(|p| p.view) }).flatten();
    if view == View::Looks { editor::close() } else { close() }
    if was == Some(view) {
        return;
    }
    let Some((look, place, dpi)) = with(|a| { let l = a.look(view); (l.clone(), a.window_place(view, &l), a.dpi) }) else { return };
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let title = match view { View::Shelf => w!("Shelf"), View::Settings => w!("Dock settings"), View::Page(_) => w!("Dock page"), View::Looks => w!("Dock looks") };
        let (w, h) = (place.right - place.left, place.bottom - place.top);
        let Ok(hwnd) = CreateWindowExW(layer::STYLE, w!("LightDockWindow"), title, WS_POPUP, place.left, place.top, w, h, None, None, Some(module.into()), None) else { return };
        let f = fonts(&look);
        let Some(canvas) = Canvas::new(w, h, dpi, &f.0, &f.1) else {
            let _ = DestroyWindow(hwnd);
            return;
        };
        // Nothing shows until it is drawn.
        let _ = ShowWindow(hwnd, SW_SHOW);
        with(|a| {
            layer::glass(hwnd, look.on(K::Glass), look.get(K::RoundPopup) > 0);
            let p = Popup { hwnd, view, canvas, look, place, shadow: None, fonts: f, plot: RECT::default(), point: None, hits: Vec::new(), tiles: Vec::new(), scroll: 0, tall: 0, body: (0, 0), hover: None, press: None, boxing: None };
            if view == View::Looks { a.editor = Some(editor::Editor::new(p)); a.draw_editor() } else { a.popup = Some(p); a.update(); a.draw_popup() }
        });
        if view == View::Shelf {
            let _ = drag::accept(hwnd, WindowDrops);
        } else if view == View::Looks {
            let _ = drag::accept(hwnd, editor::FileDrops);
        }
        let _ = SetForegroundWindow(hwnd);
        // The Looks window marks which window is open.
        if view != View::Looks { with(|a| a.draw_editor()); }
    }
}

/// The whole Shelf window takes drops.
struct WindowDrops;

impl drag::Drops for WindowDrops {
    fn over(&self, _: i32, _: i32) -> bool { with(|a| !a.sending).unwrap_or(false) }
    fn leave(&self) {}
    fn take(&self, things: Vec<Thing>) { with(|a| a.keep(things)); }
}

pub fn inside(r: &RECT, x: i32, y: i32) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

/// Drawing helpers for one pass. Each control also records where it can be clicked.
pub struct Pen<'a> { pub p: &'a mut Popup, pub dpi: i32 }

impl Pen<'_> {
    pub fn px(&self, v: i32) -> i32 { (v * self.dpi + 48) / 96 }
    /// One of the values that can be changed, in screen pixels.
    pub fn v(&self, k: K) -> i32 { self.px(self.p.look.get(k)) }
    pub fn c(&self, k: K) -> u32 { self.p.look.colour(k) }
    /// The left and right edges of the content.
    pub fn sides(&self) -> (i32, i32) { (self.v(K::PopLeft), self.p.canvas.w - self.v(K::PopRight)) }
    pub fn border(&self) -> i32 { self.v(K::Border) }

    /// Only the part that can be seen can be clicked.
    pub fn hit(&mut self, r: RECT, act: Act) {
        if let Some(r) = self.p.canvas.seen(r) { self.p.hits.push((r, act)) }
    }

    /// Text on one line around `mid`. Returns its width.
    pub fn say(&self, font: usize, s: &str, x: i32, mid: i32, right: i32, k: K) -> i32 {
        self.p.canvas.text(font, s, RECT { left: x, top: mid, right, bottom: mid }, self.c(k));
        self.p.canvas.width(font, s)
    }

    pub fn tick(&mut self, x: i32, mid: i32, on: bool) {
        let s = self.v(K::CheckSize);
        let (r, q) = (rect(x, mid - s / 2, s, s), self.v(K::RoundCheck));
        if on {
            self.p.canvas.round(r, q, self.c(K::COn));
            self.p.canvas.icon(I_CHECK, r.left, r.top, s, self.c(K::CPopup) & 0xFFFFFF);
        } else {
            self.p.canvas.outline(r, q, self.border().max(1), self.c(K::CControl));
        }
    }

    pub fn check_width(&self, label: &str) -> i32 { self.v(K::CheckSize) + self.v(K::IconGap) + 1 + self.p.canvas.width(NORMAL, label) }

    /// A checkbox with its label. Returns where the next thing can start.
    pub fn check(&mut self, x: i32, mid: i32, label: &str, on: bool, act: Act) -> i32 {
        let (w, half, edge) = (self.check_width(label), self.v(K::ButtonH) / 2, self.v(K::ButtonPad) / 2);
        let r = RECT { left: x - edge, top: mid - half, right: x + w + edge, bottom: mid + half };
        if self.p.hover == Some(act) { self.p.canvas.round(r, self.v(K::RoundButton), self.c(K::CHover)) }
        self.tick(x, mid, on);
        self.say(NORMAL, label, x + self.v(K::CheckSize) + self.v(K::IconGap) + 1, mid, x + w + 2, K::CText);
        self.hit(r, act);
        x + w + edge * 2 + self.v(K::ButtonGap) * 2
    }

    pub fn button_width(&self, label: &str) -> i32 { self.p.canvas.width(NORMAL, label) + self.v(K::ButtonPad) * 2 }

    pub fn button(&mut self, r: RECT, label: &str, picked: bool, able: bool, act: Act) {
        let fill = if picked { K::CButtonOn } else if able && self.p.hover == Some(act) { K::CButtonHover } else { K::CButton };
        self.p.canvas.round(r, self.v(K::RoundButton), self.c(fill));
        let w = self.p.canvas.width(NORMAL, label);
        self.p.canvas.text(NORMAL, label, RECT { left: r.left + ((r.right - r.left - w) / 2).max(0), right: r.right + 2, ..r }, if able { self.c(K::CText) } else { self.p.look.faint() });
        if able { self.hit(r, act) }
    }

    /// A button as wide as its label, starting at `x`. Returns where the next one starts.
    pub fn button_at(&mut self, x: i32, mid: i32, label: &str, picked: bool, able: bool, act: Act) -> i32 {
        let (w, h) = (self.button_width(label), self.v(K::ButtonH));
        self.button(rect(x, mid - h / 2, w, h), label, picked, able, act);
        x + w + self.v(K::ButtonGap)
    }

    /// The same, ending at `right`. Returns where the one before it ends.
    pub fn button_before(&mut self, right: i32, mid: i32, label: &str, able: bool, act: Act) -> i32 {
        let x = right - self.button_width(label);
        self.button_at(x, mid, label, false, able, act);
        x - self.v(K::ButtonGap) * 2
    }

    /// A square icon button around `mid`, starting at `x`. Returns where the next one starts.
    pub fn glyph(&mut self, art: &str, x: i32, mid: i32, able: bool, act: Act) -> i32 {
        let (s, b) = (self.v(K::IconPopup), self.v(K::ButtonH));
        let r = rect(x, mid - b / 2, b, b);
        if able && self.p.hover == Some(act) { self.p.canvas.round(r, self.v(K::RoundButton), self.c(K::CButtonHover)) }
        self.p.canvas.icon(art, (r.left + r.right - s) / 2, (r.top + r.bottom - s) / 2, s, if able { self.c(K::CIcon) } else { crate::looks::between(self.c(K::CIcon), self.c(K::CPopup), 0.7) });
        if able { self.hit(r, act) }
        x + b
    }

    /// Moves to the next row when `need` pixels don't fit before `right`.
    pub fn wrap(&self, x: &mut i32, mid: &mut i32, left: i32, right: i32, need: i32) {
        if *x > left && *x + need > right { *x = left; *mid += self.v(K::PopRow) }
    }

    /// A name, then buttons of which one is picked. Starts a new row when there is no room.
    pub fn choice(&mut self, x: &mut i32, mid: &mut i32, name: &str, all: &[(&str, bool, Act)]) {
        let (left, right) = self.sides();
        let label = self.p.canvas.width(NORMAL, name) + self.v(K::ButtonPad);
        let need = label + all.iter().map(|a| self.button_width(a.0) + self.v(K::ButtonGap)).sum::<i32>();
        self.wrap(x, mid, left, right, need);
        self.say(NORMAL, name, *x, *mid, right, K::CLabel);
        *x += label;
        for (label, on, act) in all {
            self.wrap(x, mid, left, right, self.button_width(label));
            *x = self.button_at(*x, *mid, label, *on, true, *act);
        }
        *x += self.v(K::ButtonPad) * 2;
    }

    /// The window's background, drawn first. What follows stays between the two strips.
    pub fn begin(&mut self) {
        let (w, h) = (self.p.canvas.w, self.p.canvas.h);
        self.p.body = (self.v(K::PopHeader).min(h / 2), h - self.v(K::PopFooter).min(h / 2));
        self.p.hits.clear();
        self.p.canvas.thick = self.p.look.get(K::IconLine);
        self.p.canvas.clip(None);
        self.p.canvas.ground(rect(0, 0, w, h), self.v(K::RoundPopup), self.c(K::CPopup), self.border(), self.c(K::CBorder));
        let edge = self.border();
        self.p.canvas.clip(Some(RECT { left: edge, top: self.p.body.0.max(edge), right: w - edge, bottom: self.p.body.1.min(h - edge) }));
    }

    /// The middle of the bottom strip, for its buttons.
    pub fn foot(&self) -> i32 { (self.p.body.1 + self.p.canvas.h) / 2 }

    /// The two strips and the scroll mark. `room` is what the buttons in the bottom strip need.
    pub fn frame(&mut self, title: &str, note: &str, foot: &str, room: i32) {
        self.p.canvas.clip(None);
        let (w, h, edge) = (self.p.canvas.w, self.p.canvas.h, self.border());
        let ((top, end), (left, right)) = (self.p.body, self.sides());
        let line = self.px(1);
        if top > 0 {
            self.p.canvas.fill(rect(edge, top - line, w - edge * 2, line), self.c(K::CLine));
            let b = self.v(K::ButtonH);
            let x = right.max(w - self.px(12)) - b;
            let x = x.min(w - edge - b);
            self.glyph(I_CLOSE, x, top / 2, true, Act::Close);
            let n = self.p.canvas.width(NORMAL, note);
            let at = x - self.v(K::ButtonPad) - n;
            self.say(NORMAL, note, at, top / 2, at + n + 2, K::CLabel);
            self.say(TITLE, title, left, top / 2, at, K::CText);
        }
        if end < h {
            self.p.canvas.fill(rect(edge, end, w - edge * 2, line), self.c(K::CLine));
            self.say(SMALL, foot, left, self.foot(), right - room, K::CLabel);
        }
        let view = end - top;
        if self.p.tall > view && view > 0 {
            let long = (view * view / self.p.tall).max(self.px(24)).min(view);
            let at = top + (view - long) * self.p.scroll / (self.p.tall - view);
            self.p.canvas.round(rect(w - edge - self.px(5), at + 2, self.px(4), long - 4), self.px(2), self.c(K::CControl));
        }
    }

    fn settings(&mut self, cfg: &Config) {
        let (left, right) = self.sides();
        let row = self.v(K::PopRow);
        let start = self.p.body.0 - self.p.scroll;
        let (mut x, mut mid) = (left, start + self.v(K::PopTop) + row / 2);
        let e = cfg.every;
        self.choice(&mut x, &mut mid, "Update every", &[("1 s", e == 1, Act::Every(1)), ("2 s", e == 2, Act::Every(2)), ("5 s", e == 5, Act::Every(5)), ("10 s", e == 10, Act::Every(10))]);
        self.choice(&mut x, &mut mid, "Temperatures in", &[("°C", !cfg.fahrenheit, Act::Fahrenheit(false)), ("°F", cfg.fahrenheit, Act::Fahrenheit(true))]);
        (x, mid) = (left, mid + row);
        for (label, on, act) in [("Pause while an app is full screen", cfg.pause, Act::Pause), ("Animations", cfg.animate, Act::Animate)] {
            let need = self.check_width(label);
            self.wrap(&mut x, &mut mid, left, right, need);
            x = self.check(x, mid, label, on, act);
        }
        let (tick, art, gap) = (self.v(K::CheckSize), self.v(K::IconPopup), self.v(K::IconGap));
        let name_at = left + tick + gap + art + gap;
        let names = cfg.list.iter().map(|s| self.p.canvas.width(NORMAL, kind(s.id).name)).max().unwrap_or(0);
        let parts_at = name_at + names + self.v(K::ButtonPad) * 2;
        let b = self.v(K::ButtonH);
        // Every row keeps the same room at its end, so the buttons line up.
        let ends = right - b * 2 - self.button_width("Move right") - self.v(K::ButtonGap);
        for (name, side) in [("Left side", Side::Left), ("Middle", Side::Middle), ("Right side", Side::Right)] {
            if !cfg.list.iter().any(|s| s.side == side) { continue }
            mid += row / 2 + self.v(K::PopSection) + self.p.canvas.height(SMALL) / 2;
            self.say(SMALL, name, left, mid, right, K::CLabel);
            mid += self.p.canvas.height(SMALL) / 2 + row / 2;
            for s in cfg.list.iter().filter(|s| s.side == side) {
                let k = kind(s.id);
                self.tick(left, mid, s.on);
                let ink = if s.on { self.c(K::CText) } else { self.p.look.faint() };
                self.p.canvas.icon(icon(s.id), left + tick + gap, mid - art / 2, art, ink);
                self.p.canvas.text(NORMAL, k.name, rect(name_at, mid, names + 2, 0), ink);
                self.hit(RECT { left, top: mid - row / 2, right: name_at + names, bottom: mid + row / 2 }, Act::On(s.id));
                if side != Side::Middle {
                    self.glyph(I_MORE, right - b, mid, cfg.can_shift(s.id, 1), Act::Shift(s.id, 1));
                    self.glyph(I_LESS, right - b * 2, mid, cfg.can_shift(s.id, -1), Act::Shift(s.id, -1));
                    self.button_at(ends, mid, if side == Side::Left { "Move right" } else { "Move left" }, false, true, Act::OtherSide(s.id));
                }
                let mut x = parts_at;
                for (n, part) in k.parts.iter().enumerate() {
                    let need = self.check_width(part);
                    self.wrap(&mut x, &mut mid, parts_at, ends, need);
                    x = self.check(x, mid, part, s.has(1 << n), Act::Part(s.id, 1 << n));
                }
                for (n, (name, least, most, _)) in k.steps.iter().enumerate() {
                    let digit = self.p.canvas.width(NORMAL, "8") * 2;
                    let need = self.p.canvas.width(NORMAL, name) + gap + b * 2 + digit;
                    self.wrap(&mut x, &mut mid, parts_at, ends, need);
                    x += self.say(NORMAL, name, x, mid, right, K::CText) + gap;
                    let t = s.steps[n].to_string();
                    x = self.glyph(I_MINUS, x, mid, s.steps[n] > *least, Act::Step(s.id, n, -1));
                    self.say(NORMAL, &t, x + (digit - self.p.canvas.width(NORMAL, &t)) / 2, mid, right, K::CText);
                    x = self.glyph(I_PLUS, x + digit, mid, s.steps[n] < *most, Act::Step(s.id, n, 1)) + self.v(K::ButtonPad);
                }
                mid += row;
            }
            mid -= row;
        }
        self.p.tall = mid + row / 2 + self.v(K::PopBottom) - start;
        let room = self.button_width("Restore defaults") + self.button_width("Looks") + self.v(K::ButtonGap) * 4;
        self.frame("Dock settings", "", "Right-click an item on the dock to hide it quickly.", room);
        if self.p.body.1 < self.p.canvas.h {
            let x = self.button_before(right, self.foot(), "Looks", true, Act::Looks);
            self.button_before(x, self.foot(), "Restore defaults", true, Act::Reset);
        }
    }

    fn shelf(&mut self, shelf: &crate::store::Shelf) {
        let (left, right) = self.sides();
        let (gap, least, high) = (self.v(K::TileGap), self.v(K::TileW), self.v(K::TileH));
        let room = right - left;
        let across = match self.p.look.get(K::TileRow) { 0 => ((room + gap) / (least + gap)).max(1), n => n };
        let wide = ((room + gap) / across - gap).max(self.px(8));
        let (top, origin) = (self.v(K::PopTop), self.p.body.0 - self.p.scroll);
        self.p.tiles = (0..shelf.list.len() as i32).map(|n| rect(left + n % across * (wide + gap), top + n / across * (high + gap), wide, high)).collect();
        self.p.tall = self.p.tiles.last().map_or(0, |r| r.bottom + self.v(K::PopBottom));
        let on = |k: K| self.p.look.on(k);
        let (ticks, closes, icons, names, types) = (on(K::TileTick), on(K::TileClose), on(K::TileIcon), on(K::TileName), on(K::TileType));
        let (pad, tick, art, x) = (self.v(K::TilePad), self.v(K::CheckSize), self.v(K::IconTile), self.v(K::IconPopup));
        let (name_h, type_h) = (self.p.canvas.height(NORMAL), self.p.canvas.height(SMALL));
        let head = if ticks || closes { tick.max(x) } else { 0 };
        let words = if names { name_h } else { 0 } + if types { type_h } else { 0 };
        // Low tiles hold everything on one line.
        let stacked = high >= pad * 2 + head + words;
        for (n, e) in shelf.list.iter().enumerate() {
            let r = RECT { top: self.p.tiles[n].top + origin, bottom: self.p.tiles[n].bottom + origin, ..self.p.tiles[n] };
            if r.bottom < self.p.body.0 || r.top > self.p.body.1 { continue }
            let over = matches!(self.p.hover, Some(Act::Tile(i) | Act::Tick(i) | Act::Gone(i)) if i == n);
            let q = self.v(K::RoundTile);
            self.p.canvas.round(r, q, self.c(if e.on { K::CTileOn } else if over { K::CTileHover } else { K::CTile }));
            if e.on { self.p.canvas.outline(r, q, self.border().max(1), self.c(K::COn)) }
            self.hit(r, Act::Tile(n));
            let kind_of = match &e.thing { Thing::File(_) => I_FILE, t if t.is_link() => I_LINK, _ => I_WORDS };
            let (mut a, mut b) = (r.left + pad, r.right - pad);
            let line = if stacked { r.top + pad + head / 2 } else { (r.top + r.bottom) / 2 };
            // Buttons in the corners take the whole corner, so they are easy to hit.
            let corner = RECT { bottom: if stacked { r.top + pad * 3 / 2 + head } else { r.bottom }, ..r };
            if closes {
                let c = RECT { left: b - x - pad / 2, ..corner };
                if self.p.hover == Some(Act::Gone(n)) { self.p.canvas.round(rect(b - x - pad / 3, line - x / 2 - pad / 3, x + pad / 3 * 2, x + pad / 3 * 2), self.v(K::RoundButton), self.c(K::CButtonHover)) }
                self.p.canvas.icon(I_CLOSE, b - x, line - x / 2, x, self.c(K::CIcon));
                self.hit(c, Act::Gone(n));
                b -= x + pad / 2;
            }
            if ticks {
                self.tick(a, line, e.on);
                self.hit(RECT { right: a + tick + pad / 2, ..corner }, Act::Tick(n));
                a += tick + self.v(K::IconGap);
            }
            if stacked {
                let mut foot = r.bottom - pad;
                (a, b) = (r.left + pad, r.right - pad / 2);
                if types { self.say(SMALL, &e.thing.note(), a, foot - type_h / 2, b, K::CLabel); foot -= type_h }
                if names { self.say(NORMAL, e.thing.name(), a, foot - name_h / 2, b, K::CText); foot -= name_h }
                let (from, gap) = (r.top + pad + head, self.px(4));
                if icons && foot - from >= art { self.p.canvas.icon(kind_of, a, foot - art - ((foot - from - art) / 2).min(gap), art, self.c(K::CIcon)) }
            } else {
                let art = art.min(r.bottom - r.top - 2);
                if icons { self.p.canvas.icon(kind_of, a, line - art / 2, art, self.c(K::CIcon)); a += art + self.v(K::IconGap) }
                if types {
                    let note = e.thing.note();
                    let w = self.p.canvas.width(SMALL, &note);
                    // The name matters more, so the type shows only where there is room for both.
                    if b - a - w > self.px(60) || !names { self.say(SMALL, &note, b - w, line, b + 2, K::CLabel); b -= w + self.v(K::IconGap) }
                }
                if names { self.say(NORMAL, e.thing.name(), a, line, b, K::CText); }
            }
        }
        if shelf.list.is_empty() {
            let s = "Nothing here yet. Drag files or text onto the Shelf.";
            let n = self.p.canvas.width(NORMAL, s);
            self.say(NORMAL, s, ((left + right - n) / 2).max(left), self.p.body.0 + top + name_h, right, K::CLabel);
        }
        if let Some((b, _)) = &self.p.boxing {
            let b = RECT { top: b.top + origin, bottom: b.bottom + origin, ..*b };
            self.p.canvas.outline(b, 0, self.px(1), self.c(K::COn));
        }
        let (n, k) = (shelf.list.len(), shelf.selected());
        let note = if k > 0 { format!("{k} of {n} selected") } else if n == 1 { "1 item".into() } else { format!("{n} items") };
        let need = self.button_width("Copy") + self.button_width("Remove") + self.v(K::ButtonGap) * 4;
        self.frame("Shelf", &note, "Ctrl or Shift click, drag a box, or press Ctrl+A. Right-click an item for its menu.", need);
        if self.p.body.1 < self.p.canvas.h {
            let x = self.button_before(right, self.foot(), "Remove", k > 0, Act::Remove);
            self.button_before(x, self.foot(), "Copy", k > 0, Act::Copy);
        }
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
    pub fn heading(&mut self, y: &mut i32, s: &str) {
        let h = self.p.canvas.height(HEAD);
        let (left, right) = self.sides();
        self.say(HEAD, s, left, *y + h / 2, right, K::CText);
        *y += h + self.v(K::PopSection) * 2 / 3;
    }

    fn rows(&mut self, y: &mut i32, rows: &[Row]) {
        let (left, right) = self.sides();
        let (name_h, note_h) = (self.p.canvas.height(NORMAL), self.p.canvas.height(SMALL));
        let high = self.v(K::PopRowTall).max(name_h);
        let two = high >= name_h + note_h;
        let (art, gap) = (self.v(K::IconPopup), self.v(K::IconGap));
        let values = rows.iter().map(|r| self.p.canvas.width(NORMAL, &r.value)).max().unwrap_or(0);
        let on_dock = if rows.iter().any(|r| r.dock.is_some()) { self.check_width("On dock") + self.v(K::ButtonPad) * 2 } else { 0 };
        let end = right - values - on_dock - self.v(K::ButtonPad);
        for r in rows {
            let (x, mid) = (left + art + gap, *y + high / 2);
            self.p.canvas.icon(r.icon, left, mid - art / 2, art, self.c(K::CIcon));
            if two && !r.note.is_empty() {
                self.say(NORMAL, &r.name, x, mid - note_h / 2, end, K::CText);
                self.say(SMALL, &r.note, x, mid + name_h / 2, end, K::CLabel);
            } else {
                let n = self.say(NORMAL, &r.name, x, mid, end, K::CText);
                self.say(SMALL, &r.note, x + n + gap * 2, mid, end, K::CLabel);
            }
            self.say(NORMAL, &r.value, right - self.p.canvas.width(NORMAL, &r.value), mid, right + 2, if r.hot { K::CHot } else { K::CText });
            if let Some((id, bit, on)) = r.dock {
                self.check(right - values - on_dock, mid, "On dock", on, Act::Part(id, bit));
            }
            *y += high;
        }
    }

    fn facts(&mut self, y: &mut i32, all: &[(&str, String)]) {
        if !self.p.look.on(K::ShowFacts) { return }
        let ((left, right), gap) = (self.sides(), self.v(K::ButtonPad));
        // Fewer columns when a value would be cut short.
        let need = all.iter().map(|(n, v)| self.p.canvas.width(SMALL, n).max(self.p.canvas.width(HEAD, v))).max().unwrap_or(1) + gap;
        let cols = self.p.look.get(K::FactCols).min((right - left + gap) / need.max(1)).max(1);
        let (wide, name_h, value_h) = ((right - left) / cols, self.p.canvas.height(SMALL), self.p.canvas.height(HEAD));
        let high = name_h + value_h + self.v(K::PopSection);
        for (n, (name, value)) in all.iter().enumerate() {
            let (x, y) = (left + n as i32 % cols * wide, *y + n as i32 / cols * high);
            self.say(SMALL, name, x, y + name_h / 2, x + wide, K::CLabel);
            self.say(HEAD, value, x, y + name_h + value_h / 2, x + wide, K::CText);
        }
        *y += (all.len() as i32 + cols - 1) / cols * high + self.v(K::PopSection) / 2;
    }

    fn temperatures(&mut self, y: &mut i32, rows: &[Row]) {
        if !self.p.look.on(K::ShowTemps) { return }
        self.heading(y, "Temperature");
        self.rows(y, rows);
        *y += self.v(K::PopSection);
    }

    /// `step` is the time between readings in seconds, and `say` writes a value out.
    fn graph(&mut self, y: &mut i32, name: &str, past: &Past, top: f32, step: usize, say: impl Fn(f32) -> String) {
        self.p.plot = RECT::default();
        if !self.p.look.on(K::GraphH) { return }
        let ((left, right), line) = (self.sides(), self.p.canvas.height(SMALL) + self.px(2));
        let r = rect(left, *y + line, right - left, self.v(K::GraphH));
        self.p.plot = r;
        let (dim, ink, on) = (self.c(K::CLabel), self.c(K::CText), self.c(K::COn));
        let (c, v) = (&self.p.canvas, past.list());
        let last = Past::LEN - 1;
        // The newest reading is always at the right edge.
        let value = |n: usize| v.get((n + v.len()).checked_sub(Past::LEN)?).copied();
        let high = say(top);
        c.text(SMALL, name, rect(r.left, *y, right - left, line), dim);
        let n = c.width(SMALL, &high);
        c.text(SMALL, &high, rect(r.right - n, *y, n + 2, line), dim);
        for y in [r.top, (r.top + r.bottom) / 2, r.bottom - 1] { c.fill(rect(r.left, y, r.right - r.left, 1), self.c(K::CLine)) }
        if v.len() > 1 { c.graph(r, self.v(K::GraphLine) as f32, on, |x| {
            let p = x.clamp(0.0, 1.0) * last as f32;
            let (a, b) = (value(p as usize)?, value((p as usize + 1).min(last))?);
            Some(((a + (b - a) * p.fract()) / top).clamp(0.0, 1.0))
        }) }
        if v.len() < 2 {
            let s = "The graph starts at the second reading";
            let n = c.width(SMALL, s);
            c.text(SMALL, s, rect((r.left + r.right - n) / 2, r.top, n + 2, (r.bottom - r.top) / 2), dim);
        }
        let foot = r.bottom + self.px(2);
        let near = self.p.point.map(|x| (((x - r.left) * last as i32 + (r.right - r.left) / 2) / (r.right - r.left).max(1)).clamp(0, last as i32) as usize);
        match near.and_then(|n| Some((n, value(n)?))) {
            Some((n, v)) => {
                let x = r.left + (r.right - r.left - 1) * n as i32 / last as i32;
                c.fill(rect(x, r.top, 1, r.bottom - r.top), dim);
                let at = r.bottom - 1 - ((r.bottom - r.top - 2) as f32 * (v / top).clamp(0.0, 1.0)) as i32;
                let dot = self.px(2) + self.v(K::GraphLine);
                c.round(rect(x - dot, at - dot, dot * 2 + 1, dot * 2 + 1), dot, on);
                let s = format!("{}, {}", say(v), if n == last { "now".into() } else { ago((last - n) * step) });
                let wide = c.width(SMALL, &s);
                c.text(SMALL, &s, rect((x - wide / 2).clamp(r.left, (r.right - wide).max(r.left)), foot, wide + 2, line), ink);
            }
            None => {
                c.text(SMALL, &ago(last * step), rect(r.left, foot, right - left, line), dim);
                let n = c.width(SMALL, "Now");
                c.text(SMALL, "Now", rect(r.right - n, foot, n + 2, line), dim);
            }
        }
        *y = foot + line + self.v(K::PopSection);
    }

    fn page(&mut self, id: Id, a: &App) {
        let (n, past, d, every) = (&a.reader.now, &a.reader.past, &a.detail, a.cfg.every as usize);
        let shown = |id: Id, bit: u8| a.cfg.list.iter().any(|s| s.id == id && s.has(bit));
        let start = self.p.body.0 - self.p.scroll;
        let mut y = start + self.v(K::PopTop);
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
                self.temperatures(&mut y, &[cpu()]);
                let list = programs(d.most_cpu(), &|p| format!("{:.1}%", p.cpu));
                if self.p.look.on(K::ShowApps) {
                    self.heading(&mut y, "Using the most");
                    self.rows(&mut y, &list);
                    // Room for five, so the window doesn't change size once they are known.
                    y += self.v(K::PopRowTall).max(self.p.canvas.height(NORMAL)) * (5 - list.len() as i32);
                }
            }
            Id::Ram => {
                let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
                unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
                self.graph(&mut y, "Use", &past.ram, 100.0, every, percent);
                self.facts(&mut y, &[("Use", or(Some(n.ram))), ("Used", size(n.ram_used)), ("Free", size(m.ullAvailPhys)), ("Total", size(m.ullTotalPhys))]);
                if self.p.look.on(K::ShowApps) {
                    self.heading(&mut y, "Using the most");
                    self.rows(&mut y, &programs(d.most_memory(), &|p| size(p.memory)));
                    y += self.v(K::PopSection);
                }
                self.temperatures(&mut y, &[ram()]);
            }
            Id::Gpu => {
                self.graph(&mut y, "Use", &past.gpu, 100.0, every, percent);
                self.facts(&mut y, &[("Use", or(n.gpu)), ("Memory used", size(d.gpu_memory))]);
                self.temperatures(&mut y, &[Row { note: d.gpu_name.clone().unwrap_or_default(), ..gpu() }]);
            }
            Id::Ssd => {
                self.graph(&mut y, "Active time", &past.ssd, 100.0, every, percent);
                self.facts(&mut y, &[("Active", or(n.ssd)), ("Reading", size(n.ssd_read) + "/s"), ("Writing", size(n.ssd_write) + "/s"), ("Free on C:", d.free.map_or("No reading".into(), |f| size(f.0)))]);
                self.temperatures(&mut y, &[ssd()]);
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
                self.temperatures(&mut y, &[cell()]);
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
                y += self.v(K::PopSection);
                self.heading(&mut y, "Temperature settings");
                let ((left, _), row) = (self.sides(), self.v(K::PopRow));
                let (e, w, f) = (a.cfg.every, a.cfg.warn, a.cfg.fahrenheit);
                y += row / 2;
                let mut x = left;
                self.choice(&mut x, &mut y, "Unit", &[("°C", !f, Act::Fahrenheit(false)), ("°F", f, Act::Fahrenheit(true))]);
                self.choice(&mut x, &mut y, "Update every", &[("1 s", e == 1, Act::Every(1)), ("2 s", e == 2, Act::Every(2)), ("5 s", e == 5, Act::Every(5)), ("10 s", e == 10, Act::Every(10))]);
                (x, y) = (left, y + row);
                self.choice(&mut x, &mut y, "Turn icons orange at", &[("Never", w == 0, Act::Warn(0)), (&a.degrees(70), w == 70, Act::Warn(70)), (&a.degrees(85), w == 85, Act::Warn(85)), (&a.degrees(95), w == 95, Act::Warn(95))]);
                y += row;
                let high = shown(Id::Temps, 1);
                self.check(left, y, "Show the highest reading beside the thermometer", high, Act::Part(Id::Temps, 1));
                y += row / 2;
                button = "Copy readings";
            }
        }
        self.p.tall = y + self.v(K::PopBottom) - start;
        let room = self.button_width(button) + self.v(K::ButtonPad);
        self.frame(title, "", &note, room);
        if self.p.body.1 < self.p.canvas.h { self.button_before(self.sides().1, self.foot(), button, able, Act::Foot(id)); }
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
    pub fn look(&self, v: View) -> Look { v.win().map_or_else(|| self.looks.all().clone(), |w| self.looks.look(w)) }

    /// Where a window goes: under the bar, kept on the screen.
    pub fn window_place(&self, view: View, l: &Look) -> RECT {
        let mut top = RECT::default();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut top);
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY), &mut m);
        }
        let s = m.rcMonitor;
        let v = |k: K| self.px(l.get(k));
        let (w, h) = match view { View::Shelf => (v(K::ShelfW), v(K::ShelfH)), View::Settings | View::Looks => (v(K::SetW), v(K::SetH)), View::Page(_) => (v(K::PageW), v(K::PageH)) };
        // The Looks window leaves room for the window it changes, as long as it stays usable itself.
        let w = if view == View::Looks { w.min((s.right - s.left - w - v(K::PopSide) * 3).max(w * 2 / 3)) } else { w };
        let (w, y) = (w.min(s.right - s.left), top.bottom + v(K::PopDistance));
        let h = h.min(s.bottom - y - self.px(4)).max(self.px(80));
        let side = v(K::PopSide).min(s.right - s.left - w);
        // The Shelf is in the middle, but makes way for the Looks window on the left.
        let x = match view { View::Shelf if self.editor.is_none() => (s.left + s.right - w) / 2, View::Looks => s.left + side, _ => s.right - w - side };
        rect(x, y, w, h)
    }

    /// Gives a window the place, fonts and size its look asks for. `tall` is for windows that are only as tall as what they hold.
    pub fn shape(&self, p: &mut Popup, tall: Option<i32>) {
        let mut r = self.window_place(p.view, &p.look);
        if let Some(t) = tall { r.bottom = r.bottom.min(r.top + t.max(self.px(40))) }
        let (w, h, f) = (r.right - r.left, r.bottom - r.top, fonts(&p.look));
        if (p.canvas.w, p.canvas.h) != (w, h) || p.fonts != f {
            if let Some(c) = Canvas::new(w, h, self.dpi, &f.0, &f.1) { (p.canvas, p.fonts) = (c, f) }
        }
        p.place = r;
    }

    /// Puts a drawn window and its shadow on the screen.
    pub fn show(&self, p: &mut Popup) {
        let r = RECT { right: p.place.left + p.canvas.w, bottom: p.place.top + p.canvas.h, ..p.place };
        layer::show(p.hwnd, &p.canvas, Some((r.left, r.top)), p.canvas.w, p.canvas.h);
        if p.shadow.as_ref().is_none_or(|s| s.0 != r) {
            p.shadow = Shadow::around(Some(p.hwnd), r, self.px(p.look.get(K::RoundPopup)), self.px(p.look.get(K::ShadowPopup)), p.look.colour(K::CShadow)).map(|s| (r, s));
        }
    }

    pub fn draw_popup(&mut self) {
        let Some(mut p) = self.popup.take() else { return };
        // More passes run only when the content no longer fits the scroll position, or a page the window's height.
        for _ in 0..4 {
            let mut pen = Pen { p: &mut p, dpi: self.dpi as i32 };
            pen.begin();
            match pen.p.view { View::Shelf => pen.shelf(&self.shelf), View::Settings => pen.settings(&self.cfg), View::Page(id) => pen.page(id, self), View::Looks => {} }
            if let View::Page(_) = p.view {
                let was = p.canvas.h;
                let strips = self.px(p.look.get(K::PopHeader)) + self.px(p.look.get(K::PopFooter));
                let tall = p.tall + strips;
                self.shape(&mut p, Some(tall));
                if p.canvas.h != was { continue }
            }
            let most = (p.tall - (p.body.1 - p.body.0)).max(0);
            if p.scroll <= most { break }
            p.scroll = most;
        }
        self.show(&mut p);
        self.popup = Some(p);
    }

    /// Redraws the open window after a value changed.
    pub fn reshape_popup(&mut self) {
        let Some(mut p) = self.popup.take() else { return };
        p.look = self.look(p.view);
        p.shadow = None;
        layer::glass(p.hwnd, p.look.on(K::Glass), p.look.get(K::RoundPopup) > 0);
        self.shape(&mut p, None);
        self.popup = Some(p);
        self.draw_popup();
    }

    fn act(&mut self, act: Act, ctrl: bool, shift: bool) {
        match act {
            Act::Close => return,
            Act::Tile(n) if n < self.shelf.list.len() => self.shelf.click(n, ctrl, shift),
            Act::Tick(n) if n < self.shelf.list.len() => self.shelf.click(n, true, false),
            Act::Gone(n) if n < self.shelf.list.len() => { self.shelf.remove(n); return self.shelf_changed(); }
            Act::Remove => { self.shelf.remove_selected(); return self.shelf_changed(); }
            Act::Copy => { let t = self.shelf.chosen(); self.copy_things(&t); }
            Act::Tile(_) | Act::Tick(_) | Act::Gone(_) | Act::Foot(_) | Act::Looks | Act::Edit(_) => {}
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
    pub fn place(&self) -> RECT { self.place }
    pub fn find(&self, x: i32, y: i32, touch: i32) -> Option<Act> {
        if let Some(h) = self.hits.iter().rev().find(|(r, _)| inside(r, x, y)) { return Some(h.1) }
        // Then the nearest one whose touch area reaches this far.
        let far = |r: &RECT| {
            let gap = |v: i32, a: i32, b: i32| { let grow = ((touch - (b - a)) / 2).max(0); let d = (a - v).max(v - b + 1).max(0); (d <= grow).then_some(d) };
            Some(gap(x, r.left, r.right)?.max(gap(y, r.top, r.bottom)?))
        };
        self.hits.iter().filter_map(|(r, a)| Some((far(r)?, a))).min_by_key(|h| h.0).map(|h| *h.1)
    }
}

pub fn track(hwnd: HWND) {
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe { let _ = TrackMouseEvent(&mut t); }
}

pub fn key(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

fn moved(hwnd: HWND, x: i32, y: i32) {
    let send = with(|a| {
        let (far, touch) = (a.px(4), a.px(a.looks.all().get(K::TouchSize)));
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
            let h = p.find(x, y, touch);
            if h != p.hover {
                if p.hover.is_none() { track(hwnd) }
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

fn tile_menu(x: i32, y: i32) {
    let found = with(|a| match a.popup.as_ref()?.find(x, y, 0)? {
        Act::Tile(n) | Act::Tick(n) | Act::Gone(n) => Some((n, a.shelf.list.get(n)?.clone(), a.shelf.selected())),
        _ => None,
    }).flatten();
    let Some((n, e, k)) = found else { return };
    let mut list = vec![(1, "Copy".to_string()), (2, "Remove".to_string())];
    if e.on && k > 1 { list.extend([(3, format!("Copy the {k} selected")), (4, format!("Remove the {k} selected"))]) }
    let pick = choose(&list);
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
    if with(|a| a.editor.as_ref().is_some_and(|e| e.p.hwnd == hwnd)) == Some(true) { return editor::message(hwnd, msg, wp, lp) }
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(hwnd); }
            with(|a| {
                let touch = a.px(a.looks.all().get(K::TouchSize));
                let Some(p) = &mut a.popup else { return };
                let act = p.find(x, y, touch);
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
                let touch = a.px(a.looks.all().get(K::TouchSize));
                let p = a.popup.as_mut()?;
                let act = p.press.take()?.0;
                if p.boxing.take().is_some() { a.draw_popup(); return None }
                act.filter(|act| p.find(x, y, touch) == Some(*act))
            }).flatten();
            unsafe { let _ = ReleaseCapture(); }
            match act {
                Some(Act::Close) => close(),
                Some(Act::Foot(id)) => foot(id),
                Some(Act::Looks) => { close(); open(View::Looks) }
                Some(act) => { with(|a| a.act(act, key(VK_CONTROL), key(VK_SHIFT))); }
                None => {}
            }
        }
        WM_CAPTURECHANGED => { with(|a| if let Some(p) = &mut a.popup {
            p.press = None;
            if p.boxing.take().is_some() { a.draw_popup() }
        }); }
        WM_RBUTTONUP => tile_menu(x, y),
        WM_MOUSELEAVE => { with(|a| { if let Some(p) = &mut a.popup { (p.hover, p.point) = (None, None) } a.draw_popup(); }); }
        WM_MOUSEWHEEL => { with(|a| {
            let step = -((wp.0 >> 16) as i16 as i32) * a.px(a.looks.all().get(K::PopRow) * 2) / 120;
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
        WM_DESTROY => {
            unsafe { let _ = RevokeDragDrop(hwnd); }
            with(|a| { if a.popup.as_ref().is_some_and(|p| p.hwnd != hwnd) { return } a.popup = None; a.shelf.none(); a.detail = Default::default(); a.draw_editor(); });
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
