//! Light dock: a bar along the top of the screen.
//! One timer reads the values; the bar is redrawn only when its text changes.
#![windows_subsystem = "windows"]
mod config;
mod drag;
mod detail;
mod draw;
mod gpu;
mod helper;
mod measure;
mod mic;
mod pick;
mod popup;
mod read;
mod recent;
mod ruler;
mod store;

use config::{kind, Config, Id, Side, ICON};
use draw::Canvas;
use helper::News;
use pick::{Picked, Tool};
use popup::{Popup, View};
use recent::Recent;
use std::cell::RefCell;
use std::path::PathBuf;
use store::{Shelf, Thing};
use windows::core::{w, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Ole::{OleInitialize, RevokeDragDrop};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const APPBAR: u32 = WM_APP + 1;
const MIC: u32 = WM_APP + 2;
const NEWS: u32 = WM_APP + 3;
const FULL_SCREEN: u8 = 1;
const SCREEN_OFF: u8 = 2;
const TICK: usize = 1;
const NOTICE: usize = 2;
const ANIMATE: usize = 3;
const HINT: usize = 4;
/// How long the Shelf takes to open out or close again.
const GROW_MS: f32 = 300.0;
pub const WM_MOUSELEAVE: u32 = 0x02A3;

pub const BACK: u32 = 0x202226;
pub const HOVER: u32 = 0x34373C;
pub const TEXT: u32 = 0xF2F4F7;
pub const LINE: u32 = 0xD6DAE0;
pub const ON: u32 = 0x8CC8FF;
const OFF: u32 = 0xFF9A8C;
pub const HOT: u32 = 0xFFAB5E;

const I_MIC: &str = "9 6 9 11 10 13 12 14 14 13 15 11 15 6 14 4 12 3 10 4 9 6;5 11 6 15 9 17.5 12 18 15 17.5 18 15 19 11;12 18 12 21";
const I_MICOFF: &str = "9 9 9 11 10 13 12 14 14 13;15 10 15 6 14 4 12 3 10 4;5 11 6 15 9 17.5 12 18 16 17;12 18 12 21;4 3 20 21";
const I_CUP: &str = "4 9 17 9 17 15 16 18 12 20 9 20 5 18 4 15 4 9;17 10 20 11 20.5 13 20 15 17 16;8 3 8 6;12 3 12 6";
const I_CPU: &str = "4 4 20 4 20 20 4 20 4 4;7 13 10 8 13 16 15 12 17 12";
const I_RAM: &str = "3 7 21 7 21 17 3 17 3 7;7 10 17 10 17 14 7 14 7 10";
const I_UP: &str = "12 20 12 4;6 10 12 4 18 10";
const I_DOWN: &str = "12 4 12 20;6 14 12 20 18 14";
const I_SSD: &str = "3 6 21 6 21 18 3 18 3 6;16 14 18 14;6 10 14 10";
const I_CLOCK: &str = "12 4 16 5.1 18.9 8 20 12 18.9 16 16 18.9 12 20 8 18.9 5.1 16 4 12 5.1 8 8 5.1 12 4;12 8 12 12 15 14";
const I_SHELF: &str = "3 13 8 13 10 16 14 16 16 13 21 13;3 13 6 5 18 5 21 13 21 19 3 19 3 13";
const I_GEAR: &str = "12 9 14.1 9.9 15 12 14.1 14.1 12 15 9.9 14.1 9 12 9.9 9.9 12 9;12 3 12 6;12 18 12 21;3 12 6 12;18 12 21 12;5.6 5.6 7.8 7.8;16.2 16.2 18.4 18.4;5.6 18.4 7.8 16.2;16.2 7.8 18.4 5.6";
const I_GPU: &str = "6 6 18 6 18 18 6 18 6 6;9 3 9 6;15 3 15 6;9 18 9 21;15 18 15 21;3 9 6 9;3 15 6 15;18 9 21 9;18 15 21 15";
const I_TEXT: &str = "4 8 4 4 8 4;16 4 20 4 20 8;20 16 20 20 16 20;8 20 4 20 4 16;8 9 16 9;12 9 12 16";
const I_DROP: &str = "14 6 18 10;12 8 4 16 4 20 8 20 16 12;15 5 17 3 21 7 19 9";
const I_RULER: &str = "3 16 16 3 21 8 8 21 3 16;6.5 12.5 9 15;9.5 9.5 11 11;12.5 6.5 15 9";
const I_TEMP: &str = "10 14 10 5 10.6 3.6 12 3 13.4 3.6 14 5 14 14 15.6 16 15.8 18.4 14.6 20.4 12 21.5 9.4 20.4 8.2 18.4 8.4 16 10 14;12 9 12 17";
const I_GAUGE: &str = "4 18 3 13.5 4.2 9.2 7.4 6 12 4.6 16.6 6 19.8 9.2 21 13.5 20 18;12 15 16 9";
const I_CAP: &str = "3 8 19 8 19 16 3 16 3 8;21 11 21 13;6 11 6 13;9 11 9 13;14 4 14 20";
const I_FULL: &str = "3 8 19 8 19 16 3 16 3 8;21 11 21 13;12 5 9 12 13 12 11 19";
const I_BATT: &str = "3 8 19 8 19 16 3 16 3 8;21 11 21 13;6 11 6 13;9 11 9 13;12 11 12 13;15 11 15 13";

#[derive(Clone, Copy, PartialEq)]
enum What { Item(Id), Recent(Id, usize), Gear }

#[derive(Clone, PartialEq)]
struct Item {
    what: What,
    side: Side,
    icon: &'static str,
    color: u32,
    /// A square of this colour in place of the icon.
    swatch: Option<u32>,
    text: String,
    small: String,
    /// The widest text this item normally shows, so its neighbours don't shift about.
    room: &'static str,
}

/// The last speed test, in megabits a second.
#[derive(Default)]
pub struct Speed { pub down: Option<f32>, pub up: Option<f32>, pub busy: bool, pub failed: bool }

pub struct App {
    pub hwnd: HWND,
    pub cfg: Config,
    pub shelf: Shelf,
    pub popup: Option<Popup>,
    /// Something of ours is being dragged out, so the Shelf must not take it back in.
    pub sending: bool,
    pub reader: read::Reader,
    need: read::Need,
    pub detail: detail::Detail,
    pub recent: Recent,
    pub speed: Speed,
    /// The small window that names an icon the pointer rests on.
    hint: Option<(HWND, Canvas)>,
    mic: Option<mic::Mic>,
    awake: bool,
    /// Why reading is paused: FULL_SCREEN, SCREEN_OFF, both or neither.
    paused: u8,
    hover: Option<usize>,
    notice: Option<String>,
    /// What the bar should show, and what of it there was room for.
    wanted: Vec<Item>,
    shown: Vec<Item>,
    places: Vec<RECT>,
    /// The free space between the left and right items: where drops are taken.
    middle: (i32, i32),
    /// Something is being dragged over the bar; true while it is over the middle.
    drag: Option<bool>,
    /// How far the Shelf has opened out, 0 to 1, and when that was last moved on.
    grown: f32,
    grown_at: u64,
    canvas: Option<Canvas>,
    pub dpi: u32,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

pub fn icon(id: Id) -> &'static str {
    match id {
        Id::Text => I_TEXT, Id::Colour => I_DROP, Id::Ruler => I_RULER, Id::Temps => I_TEMP, Id::Net => I_GAUGE, Id::Gpu => I_GPU, Id::Charge => I_CAP,
        Id::Mic => I_MIC, Id::Awake => I_CUP, Id::Shelf => I_SHELF, Id::Cpu => I_CPU, Id::Ram => I_RAM,
        Id::Up => I_UP, Id::Down => I_DOWN, Id::Ssd => I_SSD, Id::Battery => I_BATT, Id::Clock => I_CLOCK,
    }
}

fn saved(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("LightDock").join(name))
}

fn load(name: &str) -> String {
    saved(name).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()
}

/// Writes beside the old file and then swaps them, so a crash can't leave half a file.
fn save(name: &str, text: &str) -> bool {
    let Some(p) = saved(name) else { return false };
    let new = p.with_extension("new");
    p.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&new, text).is_ok() && std::fs::rename(&new, &p).is_ok()
}

pub fn rate(bits: u64) -> String {
    match bits {
        0..=999_999 => format!("{} Kbps", bits / 1000),
        _ => format!("{:.1} Mbps", bits as f64 / 1e6),
    }
}

impl App {
    pub fn degrees(&self, t: i32) -> String {
        if self.cfg.fahrenheit { format!("{}°F", (t * 9 + 162) / 5) } else { format!("{t}°C") }
    }
    pub fn hot(&self, t: Option<i32>) -> bool { self.cfg.warn > 0 && t.is_some_and(|t| t >= self.cfg.warn) }

    fn read(&mut self) {
        let page = self.popup.as_ref().and_then(|p| match p.view() { View::Page(id) => Some(id), _ => None });
        let on = |id: Id, bit: u8| page == Some(id) || page == Some(Id::Temps) || self.cfg.list.iter().any(|s| s.id == id && s.on && (bit == 0 || s.has(bit)));
        let bar = |id: Id| page == Some(id) || self.cfg.list.iter().any(|s| s.id == id && s.on);
        let all = bar(Id::Temps);
        let need = read::Need {
            cpu_temp: all || on(Id::Cpu, 4), ssd_temp: all || on(Id::Ssd, 4), gpu_temp: all || on(Id::Gpu, 4),
            ssd: bar(Id::Ssd), gpu: bar(Id::Gpu) || all, net: bar(Id::Up) || bar(Id::Down) || page == Some(Id::Net),
        };
        self.reader.tick(need, need != self.need || page == Some(Id::Temps));
        self.need = need;
        if let Some(id) = page { self.detail.read(id, &self.reader) }
    }

    /// One round of the timer, also run at once when a page opens or an item is switched on.
    pub fn update(&mut self) {
        self.read();
        self.refresh(false);
        if self.popup.as_ref().is_some_and(|p| matches!(p.view(), View::Page(_))) { self.draw_popup() }
    }

    fn items(&self) -> Vec<Item> {
        let r = &self.reader.now;
        let temp = |t: i32| self.degrees(t);
        let mut v = Vec::with_capacity(self.cfg.list.len() + 1);
        for s in self.cfg.list.iter().filter(|s| s.on) {
            // Bits past the icon hold what to show; an item with nothing left falls back to its icon.
            let part = |bit: u8, t: Option<String>| t.filter(|_| s.has(bit));
            let join = |a: Option<String>, b: Option<String>| [a, b].into_iter().flatten().collect::<Vec<_>>().join("  ");
            let (mut color, mut small, mut room) = (LINE, String::new(), "");
            let mut art = icon(s.id);
            let text = match s.id {
                Id::Mic => {
                    let Some(m) = &self.mic else { continue };
                    let off = m.muted();
                    if off { (art, color) = (I_MICOFF, OFF) }
                    part(1, off.then(|| "Muted".into())).unwrap_or_default()
                }
                Id::Awake => {
                    if self.awake { color = ON }
                    part(1, self.awake.then(|| "Awake".into())).unwrap_or_default()
                }
                Id::Shelf => {
                    small = part(2, Some(format!("{} MB  {}.{}%", (r.own.0 + (1 << 19)) >> 20, r.own.1 / 10, r.own.1 % 10))).unwrap_or_default();
                    // Messages go here, in the middle, so nothing moves out from under the pointer.
                    if self.notice.is_some() && self.drag.is_none() { small.clear() }
                    match self.drag {
                        Some(true) => "Drop to keep it here".into(),
                        Some(false) => "Drag here".into(),
                        None if self.notice.is_some() => self.notice.clone().unwrap_or_default(),
                        None if s.has(1) => format!("Shelf: {}", self.shelf.list.len()),
                        None => "Shelf".into(),
                    }
                }
                Id::Text | Id::Colour | Id::Ruler => String::new(),
                Id::Temps => {
                    let high = [r.cpu_temp, r.gpu_temp, r.ssd_temp].into_iter().flatten().max();
                    if self.hot(high) { color = HOT }
                    part(1, high.map(temp)).unwrap_or_default()
                }
                Id::Gpu => {
                    if r.gpu.is_none() && r.gpu_temp.is_none() { continue }
                    if self.hot(r.gpu_temp) { color = HOT }
                    room = if s.has(2) && s.has(4) && r.gpu_temp.is_some() { "88%  88°C" } else { "88%" };
                    join(part(2, r.gpu.map(|v| format!("{v}%"))), part(4, r.gpu_temp.map(temp)))
                }
                Id::Net => {
                    let whole = |v: Option<f32>| v.map(|v| if v < 10.0 { format!("{v:.1}") } else { format!("{v:.0}") });
                    let t = [part(2, whole(self.speed.down)), part(4, whole(self.speed.up))].into_iter().flatten().collect::<Vec<_>>().join(" / ");
                    if self.speed.busy { "Testing".into() } else if t.is_empty() { t } else { t + " Mbps" }
                }
                Id::Charge => {
                    if !self.reader.can_limit_charge() { continue }
                    match self.cfg.charge { 80 => color = ON, 100 => art = I_FULL, _ => {} }
                    String::new()
                }
                Id::Cpu => {
                    if self.hot(r.cpu_temp) { color = HOT }
                    room = if s.has(2) && s.has(4) && r.cpu_temp.is_some() { "100%  88°C" } else { "100%" };
                    join(part(2, Some(r.cpu.map_or("...".into(), |c| format!("{c}%")))), part(4, r.cpu_temp.map(temp)))
                }
                Id::Ram => join(part(2, Some(format!("{}%", r.ram))), part(4, Some(format!("{:.1} GB", r.ram_used as f64 / 1073741824.0)))),
                Id::Up | Id::Down => {
                    room = "888 Kbps";
                    part(2, Some(rate(if s.id == Id::Up { r.up } else { r.down }))).unwrap_or_default()
                }
                Id::Ssd => {
                    if r.ssd.is_none() && r.ssd_temp.is_none() { continue }
                    if self.hot(r.ssd_temp) { color = HOT }
                    room = if s.has(2) && s.has(4) && r.ssd_temp.is_some() { "88%  88°C" } else { "" };
                    join(part(2, r.ssd.map(|v| format!("{v}%"))), part(4, r.ssd_temp.map(temp)))
                }
                Id::Battery => {
                    let Some((p, plugged)) = r.battery else { continue };
                    if plugged { color = ON }
                    part(2, Some(format!("{p}%"))).unwrap_or_default()
                }
                Id::Clock => {
                    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
                    let t = unsafe { GetLocalTime() };
                    let date = format!("{} {}", t.wDay, MONTHS[(t.wMonth as usize + 11) % 12]);
                    join(part(2, Some(date)), part(1, Some(format!("{:02}:{:02}", t.wHour, t.wMinute))))
                }
            };
            let has_icon_part = kind(s.id).parts.first() == Some(&"Icon");
            if (has_icon_part && !s.has(ICON) || s.id == Id::Clock) && !text.is_empty() { art = "" }
            if text.is_empty() { room = "" }
            v.push(Item { what: What::Item(s.id), side: s.side, icon: art, color, swatch: None, text, small, room });
            let some = |n: usize| Item { what: What::Recent(s.id, n), side: s.side, icon: "", color, swatch: None, text: String::new(), small: String::new(), room: "" };
            match s.id {
                Id::Text => v.extend(self.recent.texts.iter().take(s.steps[0] as usize).enumerate().map(|(n, t)| Item { text: recent::short(t, s.steps[1] as usize), ..some(n) })),
                Id::Colour => v.extend(self.recent.colours.iter().take(s.steps[0] as usize).enumerate().map(|(n, c)| Item { swatch: Some(*c), ..some(n) })),
                _ => {}
            }
        }
        v.push(Item { what: What::Gear, side: Side::Right, icon: I_GEAR, color: LINE, swatch: None, text: self.notice.clone().filter(|_| !v.iter().any(|i: &Item| i.what == What::Item(Id::Shelf))).unwrap_or_default(), small: String::new(), room: "" });
        v
    }

    pub fn px(&self, v: i32) -> i32 {
        (v * self.dpi as i32 + 48) / 96
    }

    /// Redraws only if something on the bar is different from last time.
    pub fn refresh(&mut self, force: bool) {
        let items = self.items();
        if !force && items == self.wanted {
            return;
        }
        self.wanted = items;
        self.paint_canvas();
        unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); }
    }

    fn paint_canvas(&mut self) {
        let mut size = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut size); }
        if size.right <= 0 || size.bottom <= 0 {
            return;
        }
        if self.canvas.as_ref().is_none_or(|c| (c.w, c.h) != (size.right, size.bottom)) {
            self.canvas = Canvas::new(size.right, size.bottom, self.dpi, &[(12, 400), (10, 400)]);
        }
        let Some(c) = &self.canvas else { return };
        let (pad, gap, art, edge) = (self.px(8), self.px(7), self.px(16), self.px(4));
        let wide = |i: &Item| {
            let mut w = pad * 2;
            if !i.icon.is_empty() || i.swatch.is_some() { w += art }
            for (font, t, room) in [(0, i.text.as_str(), i.room), (1, i.small.as_str(), "")] {
                if t.is_empty() { continue }
                if w > pad * 2 { w += gap }
                w += c.width(font, t).max(c.width(font, room));
            }
            // Bare icons and squares sit closer together than readings do.
            if i.text.is_empty() { w - pad / 2 } else { w }
        };
        // When the screen is too narrow, the oldest recent picks go first, then the Shelf's own use.
        self.shown = self.wanted.clone();
        while self.shown.iter().map(&wide).sum::<i32>() + edge * 4 > size.right {
            if let Some(n) = self.shown.iter().rposition(|i| matches!(i.what, What::Recent(..))) { self.shown.remove(n); continue }
            match self.shown.iter_mut().find(|i| !i.small.is_empty()) { Some(i) => i.small.clear(), None => break }
        }
        let widths: Vec<i32> = self.shown.iter().map(&wide).collect();
        let sum = |side| self.shown.iter().zip(&widths).filter(|(i, _)| i.side == side).map(|(_, w)| w).sum::<i32>();
        let (mut a, mut b) = (edge, size.right - edge - sum(Side::Right));
        self.middle = (a + sum(Side::Left) + edge, b - edge);
        c.fill(size, BACK);
        self.places.clear();
        for (n, (i, w)) in self.shown.iter().zip(&widths).enumerate() {
            let mut r = RECT { top: self.px(1), bottom: size.bottom - self.px(1), ..Default::default() };
            let mut l = 0;
            match i.side {
                Side::Left => { r.left = a; a += w; }
                Side::Right => { r.left = b; b += w; }
                Side::Middle => {
                    let free = (self.middle.1 - self.middle.0).max(0);
                    let ease = 1.0 - (1.0 - self.grown).powi(3);
                    let wide = w.min(&free) + ((free - w).max(0) as f32 * ease) as i32;
                    r.left = self.middle.0 + (free - wide) / 2;
                    l = (wide - w).max(0) / 2;
                    r.right = r.left + wide;
                }
            }
            if i.side != Side::Middle { r.right = r.left + w }
            if i.side == Side::Middle {
                let (fill, line) = match self.drag { Some(true) => (0x2F6DA3, ON), Some(false) => (0x29435A, ON), None if self.hover == Some(n) => (HOVER, 0x6B727D), None => (0x2A2C30, 0x6B727D) };
                c.round(r, self.px(4), fill);
                c.outline(r, self.px(4), 1, line);
            } else if self.hover == Some(n) {
                c.round(r, self.px(4), HOVER);
            }
            l += r.left + if i.text.is_empty() { pad * 3 / 4 } else { pad };
            if let Some(rgb) = i.swatch {
                let b = RECT { left: l, top: (size.bottom - art) / 2, right: l + art, bottom: (size.bottom + art) / 2 };
                c.round(b, self.px(3), rgb);
                c.outline(b, self.px(3), 1, 0x9AA3B0);
            }
            if !i.icon.is_empty() {
                c.icon(i.icon, l, (size.bottom - art) / 2, art, i.color);
                l += art + gap;
            }
            c.text(0, &i.text, RECT { left: l, right: r.right - pad / 2, ..r }, TEXT);
            if !i.small.is_empty() {
                l += c.width(0, &i.text).max(c.width(0, i.room)) + gap;
                c.text(1, &i.small, RECT { left: l, right: r.right - pad / 2, ..r }, 0xBCC4CF);
            }
            self.places.push(r);
        }
    }

    fn at(&self, x: i32) -> Option<usize> {
        self.places.iter().position(|r| (r.left..r.right).contains(&x))
    }

    pub fn timer(&self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TICK);
            if self.paused == 0 {
                // Windows may shift the tick a little so it can share a wake-up with other programs.
                SetCoalescableTimer(Some(self.hwnd), TICK, self.cfg.every * 1000, None, self.cfg.every * 250);
            }
        }
    }

    fn pause(&mut self, why: u8, on: bool) {
        let on = on && (why != FULL_SCREEN || self.cfg.pause);
        let now = if on { self.paused | why } else { self.paused & !why };
        if self.paused != now {
            self.paused = now;
            self.timer();
            if now == 0 {
                self.reader.restart();
                self.update();
            }
        }
    }

    pub fn say(&mut self, s: String) {
        self.notice = Some(s);
        unsafe { SetTimer(Some(self.hwnd), NOTICE, 1500, None); }
        self.refresh(false);
    }

    /// Saves the settings and shows the change at once.
    pub fn changed(&mut self) {
        if !save("settings.txt", &self.cfg.text()) { self.say("Settings not saved".into()) }
        // Reads at once only if the change needs something that wasn't being read.
        self.read();
        self.refresh(true);
    }

    pub fn shelf_changed(&mut self) {
        if !save("shelf.txt", &self.shelf.text()) { self.say("Shelf not saved".into()) }
        self.refresh(false);
        self.draw_popup();
    }

    pub fn keep(&mut self, things: Vec<Thing>) {
        let some = !things.is_empty();
        match self.shelf.add(things) {
            0 if some => self.say("Already on the Shelf".into()),
            0 => {}
            _ => self.shelf_changed(),
        }
    }

    /// Notes a drag over the bar, and starts the Shelf opening or closing.
    fn dragged(&mut self, to: Option<bool>) {
        if self.drag == to { return }
        self.drag = to;
        self.grown_at = unsafe { GetTickCount64() };
        self.grow();
        self.refresh(true);
    }

    fn grow(&mut self) {
        let mut wanted = BOOL(1);
        unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut wanted as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
        let goal = if self.drag == Some(true) { 1.0 } else { 0.0 };
        let now = unsafe { GetTickCount64() };
        let step = if self.cfg.animate && wanted.as_bool() { (now - self.grown_at) as f32 / GROW_MS } else { 1.0 };
        self.grown_at = now;
        self.grown = if goal > self.grown { (self.grown + step).min(goal) } else { (self.grown - step).max(goal) };
        unsafe {
            // This timer exists only while the Shelf is moving.
            if self.grown == goal { let _ = KillTimer(Some(self.hwnd), ANIMATE); } else { SetTimer(Some(self.hwnd), ANIMATE, 15, None); }
        }
    }

    fn click(&mut self, id: Id) {
        match id {
            Id::Clock => {
                let t = unsafe { GetLocalTime() };
                let s = format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond);
                let done = drag::copy(self.hwnd, &[Thing::Text(s.clone())]).is_ok();
                self.say(if done { format!("Copied {s}") } else { "Copy failed".into() });
            }
            Id::Awake => {
                self.awake = !self.awake;
                let on = if self.awake { ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { EXECUTION_STATE(0) };
                unsafe { SetThreadExecutionState(ES_CONTINUOUS | on); }
                self.refresh(false);
            }
            Id::Mic => {
                if !self.mic.as_ref().is_some_and(|m| m.toggle()) {
                    self.say("Mic not found".into());
                }
                self.refresh(false);
            }
            Id::Charge => self.limit_charge(if self.cfg.charge == 80 { 100 } else { 80 }),
            _ => {}
        }
    }

    fn limit_charge(&mut self, percent: u8) {
        if self.reader.limit_charge(percent) {
            self.cfg.charge = percent;
            self.changed();
            self.say(format!("Charges to {percent}%"));
        } else {
            self.say("Charge limit not changed".into());
        }
    }

    /// The driver forgets the limit when the laptop restarts or wakes. Does nothing until the button has been used.
    fn keep_charge_limit(&mut self) {
        if self.cfg.charge != 0 && !self.reader.limit_charge(self.cfg.charge) { self.say("Charge limit not kept".into()) }
    }

    pub fn copy_text(&mut self, s: &str, said: String) {
        let done = drag::copy(self.hwnd, &[Thing::Text(s.into())]).is_ok();
        self.say(if done { said } else { "Copy failed".into() });
    }

    fn save_recent(&mut self) {
        if !save("colours.txt", &self.recent.text()) { self.say("Colours not saved".into()) }
        self.refresh(false);
    }

    fn copy_recent(&mut self, id: Id, n: usize) {
        if id == Id::Text {
            if let Some(t) = self.recent.texts.get(n).cloned() { self.copy_text(&t, "Text copied".into()) }
        } else if let Some(c) = self.recent.colours.get(n) {
            let s = recent::hex(*c);
            self.copy_text(&s, format!("Copied {s}"));
        }
    }

    pub fn test_speed(&mut self) {
        if self.speed.busy { return }
        self.speed = Speed { busy: true, ..Default::default() };
        helper::test_speed(self.hwnd, NEWS);
        self.refresh(false);
        self.draw_popup();
    }

    fn news(&mut self, n: News) {
        match n {
            News::Text(t) => {
                self.recent.add_text(t.clone());
                self.copy_text(&t, "Text copied".into());
            }
            News::NoText(why) => self.say(why.into()),
            News::Down(v) => self.speed.down = Some(v),
            News::Up(v) => self.speed.up = Some(v),
            News::SpeedDone { ok } => (self.speed.busy, self.speed.failed) = (false, !ok),
        }
        self.refresh(false);
        self.draw_popup();
    }

    /// The name of an item that shows only an icon.
    fn hint_text(&self) -> Option<String> {
        let i = self.shown.get(self.hover?)?;
        Some(match i.what {
            What::Gear => "Dock settings".into(),
            What::Recent(Id::Text, n) => self.recent.texts.get(n)?.split_whitespace().collect::<Vec<_>>().join(" "),
            What::Recent(_, n) => recent::hex(*self.recent.colours.get(n)?),
            What::Item(Id::Charge) => match self.cfg.charge { 0 => "Charge limit: click for 80%".into(), n => format!("Charge limit {n}%: click for {}%", 180 - n) },
            What::Item(Id::Mic) => if self.mic.as_ref()?.muted() { "Unmute microphone" } else { "Mute microphone" }.into(),
            What::Item(Id::Awake) => if self.awake { "Turn off keep awake" } else { "Keep awake" }.into(),
            What::Item(Id::Text) => "Grab text from the screen".into(),
            What::Item(Id::Colour) => "Pick a colour".into(),
            What::Item(Id::Net) => "Connection speed, download / upload".into(),
            What::Item(Id::Clock) => "Copy the time".into(),
            What::Item(id) => kind(id).name.into(),
        })
    }

    fn show_hint(&mut self) {
        let (Some(s), Some(r)) = (self.hint_text(), self.hover.and_then(|n| self.places.get(n)).copied()) else { return };
        let (Some(bar), true) = (&self.canvas, self.popup.is_none() && self.drag.is_none()) else { return };
        let w = (bar.width(0, &s) + self.px(18)).min(self.px(420));
        let h = self.px(26);
        let Some(c) = Canvas::new(w, h, self.dpi, &[(12, 400)]) else { return };
        let all = RECT { right: w, bottom: h, ..Default::default() };
        c.fill(all, 0x2F3238);
        c.outline(all, 0, 1, 0x5A606B);
        c.text(0, &s, RECT { left: self.px(9), right: w - self.px(4), ..all }, TEXT);
        unsafe {
            let mut top = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut top);
            let x = (top.left + (r.left + r.right - w) / 2).clamp(top.left + 2, (top.right - w - 2).max(top.left + 2));
            let Ok(module) = GetModuleHandleW(None) else { return };
            let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("LightDockHint"), None, WS_POPUP, x, top.bottom + self.px(4), w, h, None, None, Some(module.into()), None) else { return };
            self.hint = Some((hwnd, c));
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    /// Reserves a strip along the top edge, the way the taskbar does along the bottom.
    fn place(&mut self) {
        unsafe {
            self.dpi = GetDpiForWindow(self.hwnd).max(96);
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY), &mut m);
            let h = self.px(25);
            let mut d = bar(self.hwnd);
            d.uEdge = ABE_TOP;
            d.rc = m.rcMonitor;
            d.rc.bottom = d.rc.top + h;
            SHAppBarMessage(ABM_QUERYPOS, &mut d);
            d.rc.bottom = d.rc.top + h;
            SHAppBarMessage(ABM_SETPOS, &mut d);
            let _ = MoveWindow(self.hwnd, d.rc.left, d.rc.top, d.rc.right - d.rc.left, h, true);
        }
        self.canvas = None;
        self.refresh(true);
    }
}

fn bar(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: APPBAR, ..Default::default() }
}

/// Runs `f` on the app, unless the app is already busy (a message sent by our own call).
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Shows a menu at the pointer and returns the number picked, or 0. An entry numbered 0 is a
/// plain label. The menu runs its own message loop, so the app must not be borrowed here.
pub fn choose(hwnd: HWND, entries: &[(usize, String)]) -> usize {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        for (n, label) in entries {
            // "&" marks a shortcut letter in menus and a tab starts a second column, so neither is passed as is.
            let u: Vec<u16> = label.replace('&', "&&").replace('\t', " ").encode_utf16().chain([0]).collect();
            let _ = AppendMenuW(m, if *n == 0 { MF_STRING | MF_GRAYED } else { MF_STRING }, *n, PCWSTR(u.as_ptr()));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let pick = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, None, hwnd, None).0;
        let _ = DestroyMenu(m);
        pick.max(0) as usize
    }
}

/// Called by the picker once its overlay is gone.
pub fn picked(p: Picked) {
    with(|a| match p {
        Picked::Colour(c) => {
            a.recent.add_colour(c);
            a.save_recent();
            a.copy_recent(Id::Colour, 0);
        }
        Picked::Text(t) => {
            helper::read_text(a.hwnd, NEWS, t);
            a.notice = Some("Reading text...".into());
            a.refresh(false);
        }
    });
}

fn drop_hint() {
    // Taken out first: destroying a window sends messages that need the app again.
    if let Some((h, _)) = with(|a| {
        unsafe { let _ = KillTimer(Some(a.hwnd), HINT); }
        a.hint.take()
    }).flatten() { unsafe { let _ = DestroyWindow(h); } }
}

fn recent_menu(hwnd: HWND, id: Id, n: usize) {
    // Each entry: what the menu says, what is copied, and what the bar then says.
    let Some(entries) = with(|a| {
        if id == Id::Colour { return Some(recent::forms(*a.recent.colours.get(n)?).into_iter().map(|(name, s)| (format!("Copy {name}   {s}"), s.clone(), format!("Copied {s}"))).collect::<Vec<_>>()) }
        let t = a.recent.texts.get(n)?;
        let lines = recent::lines(t);
        let mut v = vec![("Copy all".to_string(), t.clone(), "Text copied".to_string())];
        if lines.len() > 1 {
            v.push(("Copy as one line".into(), lines.join(" "), "Copied as one line".into()));
            v.extend(lines.iter().take(8).enumerate().map(|(i, l)| (format!("Copy line {}   {}", i + 1, recent::short(l, 6)), l.to_string(), format!("Line {} copied", i + 1))));
        }
        Some(v)
    }).flatten() else { return };
    let mut list: Vec<(usize, String)> = entries.iter().enumerate().map(|(i, e)| (i + 1, e.0.clone())).collect();
    let gone = list.len() + 1;
    list.push((gone, "Remove from the dock".into()));
    let pick = choose(hwnd, &list);
    with(|a| {
        if let Some((_, s, said)) = pick.checked_sub(1).and_then(|p| entries.get(p)) { a.copy_text(s, said.clone()) }
        // New text can arrive while the menu is open, so find the same entry again before removing it.
        if pick == gone {
            if id == Id::Text { a.recent.texts.retain(|t| *t != entries[0].1); a.refresh(false); } else { a.recent.colours.retain(|c| recent::hex(*c) != entries[0].1); a.save_recent(); }
        }
    });
}

fn menu(hwnd: HWND, x: i32) {
    let what = with(|a| a.at(x).map(|i| a.shown[i].what)).flatten();
    if let Some(What::Recent(id, n)) = what { return recent_menu(hwnd, id, n) }
    let mut list = Vec::new();
    if let Some(What::Item(id)) = what { list.push((1, format!("Hide {}", kind(id).name))) }
    list.extend([(2, "Dock settings".into()), (3, "Close the dock".into())]);
    match (choose(hwnd, &list), what) {
        (1, Some(What::Item(id))) => { with(|a| { a.cfg.slot(id).on = false; a.changed(); a.draw_popup(); }); }
        (2, _) => popup::open(View::Settings),
        (3, _) => unsafe { let _ = DestroyWindow(hwnd); },
        _ => {}
    }
}

/// Drops on the bar: only its free middle takes them.
struct BarDrops;

impl drag::Drops for BarDrops {
    fn over(&self, x: i32, y: i32) -> bool {
        with(|a| {
            let mut p = POINT { x, y };
            unsafe { let _ = ScreenToClient(a.hwnd, &mut p); }
            let yes = !a.sending && a.cfg.slot(Id::Shelf).on && (a.middle.0..a.middle.1).contains(&p.x);
            a.dragged(if a.sending { None } else { Some(yes) });
            yes
        }).unwrap_or(false)
    }
    fn leave(&self) { with(|a| a.dragged(None)); }
    fn take(&self, things: Vec<Thing>) { with(|a| a.keep(things)); }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp.0 & 0xffff) as i16 as i32;
    match msg {
        WM_TIMER if wp.0 == TICK => { with(|a| a.update()); }
        WM_TIMER if wp.0 == HINT => {
            unsafe { let _ = KillTimer(Some(hwnd), HINT); }
            with(|a| a.show_hint());
        }
        // Every NEWS message carries one box made by helper::post, and nothing else posts it to this window.
        NEWS => { let n = unsafe { Box::from_raw(lp.0 as *mut News) }; with(|a| a.news(*n)); }
        WM_TIMER if wp.0 == NOTICE => unsafe {
            let _ = KillTimer(Some(hwnd), NOTICE);
            with(|a| { a.notice = None; a.refresh(false); });
        },
        WM_TIMER if wp.0 == ANIMATE => { with(|a| { a.grow(); a.refresh(true); }); }
        MIC => { with(|a| a.refresh(false)); }
        APPBAR => match wp.0 as u32 {
            ABN_FULLSCREENAPP => {
                let full = lp.0 != 0;
                with(|a| a.pause(FULL_SCREEN, full));
                unsafe { let _ = SetWindowPos(hwnd, Some(if full { HWND_BOTTOM } else { HWND_TOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            }
            ABN_POSCHANGED => { popup::close(); with(|a| a.place()); }
            _ => {}
        },
        WM_DISPLAYCHANGE | WM_DPICHANGED => { popup::close(); with(|a| a.place()); }
        WM_POWERBROADCAST => {
            if wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 {
                // Windows guarantees this points at a POWERBROADCAST_SETTING for this message.
                let s = unsafe { &*(lp.0 as *const POWERBROADCAST_SETTING) };
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    with(|a| a.pause(SCREEN_OFF, s.Data[0] == 0));
                    return LRESULT(1);
                }
            }
            with(|a| { a.reader.battery(); a.refresh(false); if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC { a.keep_charge_limit() } });
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            if with(|a| a.at(x) != a.hover).unwrap_or(false) { drop_hint() }
            with(|a| {
            let h = a.at(x);
            if h != a.hover {
                if a.hover.is_none() {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&mut t); }
                }
                a.hover = h;
                if h.is_some() { unsafe { SetTimer(Some(hwnd), HINT, 500, None); } }
                a.refresh(true);
            }
        }); }
        WM_MOUSELEAVE => { drop_hint(); with(|a| { a.hover = None; a.refresh(true); }); }
        WM_LBUTTONDOWN => drop_hint(),
        WM_LBUTTONUP => match with(|a| a.at(x).map(|i| a.shown[i].what)).flatten() {
            Some(What::Gear) => popup::open(View::Settings),
            Some(What::Item(Id::Shelf)) => popup::open(View::Shelf),
            Some(What::Item(id @ (Id::Temps | Id::Cpu | Id::Ram | Id::Up | Id::Down | Id::Net | Id::Gpu | Id::Ssd | Id::Battery))) => popup::open(View::Page(id)),
            Some(What::Item(id @ (Id::Text | Id::Colour))) => {
                popup::close();
                if pick::open(if id == Id::Text { Tool::Text } else { Tool::Colour }).is_none() { with(|a| a.say("The screen can't be read".into())); }
            }
            Some(What::Item(Id::Ruler)) => { popup::close(); ruler::open(); }
            Some(What::Recent(id, n)) => { with(|a| a.copy_recent(id, n)); }
            Some(What::Item(id)) => { with(|a| a.click(id)); }
            None => {}
        },
        WM_RBUTTONUP => { drop_hint(); menu(hwnd, x) }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut p);
            with(|a| if let Some(c) = &a.canvas { let _ = BitBlt(dc, 0, 0, c.w, c.h, Some(c.dc), 0, 0, SRCCOPY); });
            let _ = EndPaint(hwnd, &p);
        },
        WM_DESTROY => unsafe {
            popup::close();
            pick::close();
            ruler::close();
            drop_hint();
            let _ = RevokeDragDrop(hwnd);
            SHAppBarMessage(ABM_REMOVE, &mut bar(hwnd));
            PostQuitMessage(0);
        },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// The small window that names an icon. It only shows its picture.
extern "system" fn hint_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg != WM_PAINT { return unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut p);
        with(|a| if let Some((_, c)) = &a.hint { let _ = BitBlt(dc, 0, 0, c.w, c.h, Some(c.dc), 0, 0, SRCCOPY); });
        let _ = EndPaint(hwnd, &p);
    }
    LRESULT(0)
}

fn main() -> Result<()> {
    if let Some(code) = helper::main() { std::process::exit(code) }
    unsafe {
        let _one = CreateMutexW(None, false, w!("Local\\LightDock"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Efficiency mode: Windows may run this program on its low-power cores.
        let eco = PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED };
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &eco as *const _ as *const _, size_of_val(&eco) as u32);
        OleInitialize(None)?;

        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module.into(), lpszClassName: w!("LightDock"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hint_proc), hInstance: module.into(), lpszClassName: w!("LightDockHint"), ..Default::default() });
        pick::register(module.into());
        ruler::register(module.into());
        popup::register(module.into(), class.hCursor);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("LightDock"), w!("Light dock"), WS_POPUP, 0, 0, 100, 25, None, None, Some(module.into()), None)?;

        let mut app = App {
            hwnd, cfg: Config::parse(&load("settings.txt")), shelf: Shelf::parse(&load("shelf.txt")), popup: None, sending: false,
            reader: read::Reader::new(), need: read::Need::default(), detail: Default::default(), recent: Recent::parse(&load("colours.txt")), speed: Speed::default(), hint: None, mic: mic::Mic::open(hwnd, MIC).ok(), awake: false, paused: 0, hover: None, notice: None,
            wanted: Vec::new(), shown: Vec::new(), places: Vec::new(), middle: (0, 0), drag: None, grown: 0.0, grown_at: 0, canvas: None, dpi: 96,
        };
        app.reader.battery();
        app.read();
        SHAppBarMessage(ABM_NEW, &mut bar(hwnd));
        APP.with(|a| *a.borrow_mut() = Some(app));
        with(|a| { a.place(); a.timer(); a.keep_charge_limit(); });
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = drag::accept(hwnd, BarDrops);
        for id in [&GUID_CONSOLE_DISPLAY_STATE, &GUID_BATTERY_PERCENTAGE_REMAINING, &GUID_ACDC_POWER_SOURCE] {
            let _ = RegisterPowerSettingNotification(hwnd.into(), id, DEVICE_NOTIFY_WINDOW_HANDLE);
        }

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        APP.with(|a| *a.borrow_mut() = None);
    }
    Ok(())
}
