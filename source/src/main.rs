//! Light dock: a bar along the top of the screen.
//! One timer reads the values; the bar is redrawn only when its text changes.
#![windows_subsystem = "windows"]
mod config;
mod drag;
mod detail;
mod draw;
mod edges;
mod editor;
mod gpu;
mod helper;
mod layer;
mod looks;
mod measure;
mod menu;
mod mic;
mod pick;
mod pixels;
mod popup;
mod read;
mod recent;
mod ruler;
mod store;

use config::{kind, Config, Id, Side, ICON};
use draw::{rect, Canvas};
use helper::News;
use layer::Shadow;
use looks::{between, Looks, K};
use menu::choose;
use pick::{Picked, Tool};
use popup::{Popup, View};
use recent::Recent;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::SystemTime;
use store::{Shelf, Thing};
use windows::core::{w, Result, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Ole::{OleInitialize, RevokeDragDrop};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, TrackMouseEvent, MOD_ALT, MOD_CONTROL, TME_LEAVE, TRACKMOUSEEVENT, VK_HOME};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const APPBAR: u32 = WM_APP + 1;
const MIC: u32 = WM_APP + 2;
pub const NEWS: u32 = WM_APP + 3;
const FULL_SCREEN: u8 = 1;
const SCREEN_OFF: u8 = 2;
const TICK: usize = 1;
const NOTICE: usize = 2;
const ANIMATE: usize = 3;
const HINT: usize = 4;
pub const WM_MOUSELEAVE: u32 = 0x02A3;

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
const I_PIXELS: &str = "12 3 12 21;3 12 21 12;9 3 15 3;9 21 15 21;3 9 3 15;21 9 21 15";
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
    color: K,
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
    /// The Looks window, which can be open beside another.
    pub editor: Option<editor::Editor>,
    pub looks: Looks,
    /// Earlier looks, newest last.
    pub undo: Vec<Looks>,
    /// What was wrong with the last look file.
    pub look_notes: Vec<String>,
    /// When the look file last changed, to notice edits made outside the dock.
    look_time: Option<SystemTime>,
    bar_shadow: Option<(RECT, Shadow)>,
    /// Something of ours is being dragged out, so the Shelf must not take it back in.
    pub sending: bool,
    pub reader: read::Reader,
    need: read::Need,
    pub detail: detail::Detail,
    pub recent: Recent,
    pub speed: Speed,
    /// The small window that names an icon the pointer rests on.
    hint: Option<HWND>,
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
    /// The margin above a floating bar.
    above: i32,
    pub dpi: u32,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

pub fn icon(id: Id) -> &'static str {
    match id {
        Id::Text => I_TEXT, Id::Colour => I_DROP, Id::Ruler => I_RULER, Id::Pixels => I_PIXELS, Id::Temps => I_TEMP, Id::Net => I_GAUGE, Id::Gpu => I_GPU, Id::Charge => I_CAP,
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
        self.watch_look();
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
            let (mut color, mut small, mut room) = (K::CIcon, String::new(), "");
            let mut art = icon(s.id);
            let text = match s.id {
                Id::Mic => {
                    let Some(m) = &self.mic else { continue };
                    let off = m.muted();
                    if off { (art, color) = (I_MICOFF, K::COff) }
                    part(1, off.then(|| "Muted".into())).unwrap_or_default()
                }
                Id::Awake => {
                    if self.awake { color = K::COn }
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
                Id::Text | Id::Colour | Id::Ruler | Id::Pixels => String::new(),
                Id::Temps => {
                    let high = [r.cpu_temp, r.gpu_temp, r.ssd_temp].into_iter().flatten().max();
                    if self.hot(high) { color = K::CHot }
                    part(1, high.map(temp)).unwrap_or_default()
                }
                Id::Gpu => {
                    if r.gpu.is_none() && r.gpu_temp.is_none() { continue }
                    if self.hot(r.gpu_temp) { color = K::CHot }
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
                    match self.cfg.charge { 80 => color = K::COn, 100 => art = I_FULL, _ => {} }
                    String::new()
                }
                Id::Cpu => {
                    if self.hot(r.cpu_temp) { color = K::CHot }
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
                    if self.hot(r.ssd_temp) { color = K::CHot }
                    room = if s.has(2) && s.has(4) && r.ssd_temp.is_some() { "88%  88°C" } else { "" };
                    join(part(2, r.ssd.map(|v| format!("{v}%"))), part(4, r.ssd_temp.map(temp)))
                }
                Id::Battery => {
                    let Some((p, plugged)) = r.battery else { continue };
                    if plugged { color = K::COn }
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
        v.push(Item { what: What::Gear, side: Side::Right, icon: I_GEAR, color: K::CIcon, swatch: None, text: self.notice.clone().filter(|_| !v.iter().any(|i: &Item| i.what == What::Item(Id::Shelf))).unwrap_or_default(), small: String::new(), room: "" });
        v
    }

    /// Where the bar ends on the screen.
    pub fn bar_end(&self) -> i32 {
        let mut r = RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd, &mut r); }
        r.bottom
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
    }

    fn paint_canvas(&mut self) {
        let mut size = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut size); }
        if size.right <= 0 || size.bottom <= 0 {
            return;
        }
        let (look, dpi) = (self.looks.all().clone(), self.dpi as i32);
        let v = |k: K| (look.get(k) * dpi + 48) / 96;
        let c = |k: K| look.colour(k);
        if self.canvas.as_ref().is_none_or(|c| (c.w, c.h) != (size.right, size.bottom)) {
            self.canvas = Canvas::new(size.right, size.bottom, self.dpi, &look.font, &[(look.get(K::TextBar), look.get(K::WeightNormal)), (look.get(K::TextBarSmall), look.get(K::WeightNormal))]);
        }
        let Some(mut canvas) = self.canvas.take() else { return };
        canvas.thick = look.get(K::IconLine);
        let (mut pad, gap, art, edge, between_items) = (v(K::BarPad), v(K::IconGap), v(K::IconBar).min(size.bottom), v(K::BarEdge), v(K::BarGap));
        // Bare icons and squares sit closer together than readings do.
        let side_of = |i: &Item, pad: i32| if i.text.is_empty() { pad * 3 / 4 } else { pad };
        let wide = |i: &Item, pad: i32| {
            let mut w = side_of(i, pad) * 2;
            let mut any = !i.icon.is_empty() || i.swatch.is_some();
            if any { w += art }
            for (font, t, room) in [(0, i.text.as_str(), i.room), (1, i.small.as_str(), "")] {
                if t.is_empty() { continue }
                if any { w += gap }
                any = true;
                w += canvas.width(font, t).max(canvas.width(font, room));
            }
            w + between_items
        };
        // When the screen is too narrow, the Shelf's own use goes first, then up to half of the space inside items,
        // then the oldest recent picks, then the Shelf's words.
        self.shown = self.wanted.clone();
        let least = pad / 2;
        while self.shown.iter().map(|i| wide(i, pad)).sum::<i32>() + edge * 4 > size.right {
            if let Some(i) = self.shown.iter_mut().find(|i| !i.small.is_empty()) { i.small.clear(); continue }
            if pad > least { pad -= 1; continue }
            if let Some(n) = self.shown.iter().rposition(|i| matches!(i.what, What::Recent(..))) { self.shown.remove(n); continue }
            match self.shown.iter_mut().find(|i| i.side == Side::Middle && !i.text.is_empty()) { Some(i) => i.text.clear(), None => break }
        }
        let widths: Vec<i32> = self.shown.iter().map(|i| wide(i, pad)).collect();
        let sum = |side| self.shown.iter().zip(&widths).filter(|(i, _)| i.side == side).map(|(_, w)| w).sum::<i32>();
        let (mut a, mut b) = (edge, size.right - edge - sum(Side::Right) + between_items);
        self.middle = (a + sum(Side::Left) + edge, b - between_items - edge);
        canvas.ground(size, v(K::RoundBar), c(K::CBar), if look.on(K::BarFloat) { v(K::Border) } else { 0 }, c(K::CBorder));
        self.places.clear();
        let inset = v(K::BarInset).min(size.bottom / 3);
        let round = v(K::RoundItem);
        for (n, (i, w)) in self.shown.iter().zip(&widths).enumerate() {
            let w = w - between_items;
            let mut r = RECT { top: inset, bottom: size.bottom - inset, ..Default::default() };
            let mut l = 0;
            match i.side {
                Side::Left => { r.left = a; a += w + between_items; }
                Side::Right => { r.left = b; b += w + between_items; }
                Side::Middle => {
                    let free = (self.middle.1 - self.middle.0).max(0);
                    let ease = 1.0 - (1.0 - self.grown).powi(3);
                    let wide = w.min(free) + ((free - w).max(0) as f32 * ease) as i32;
                    r.left = self.middle.0 + (free - wide) / 2;
                    l = (wide - w).max(0) / 2;
                    r.right = r.left + wide;
                }
            }
            if i.side != Side::Middle { r.right = r.left + w }
            if i.side == Side::Middle {
                let (fill, line) = match self.drag {
                    Some(true) => (c(K::CButtonOn), c(K::COn)),
                    Some(false) => (between(c(K::CShelf), c(K::CButtonOn), 0.35), c(K::COn)),
                    None => (c(if self.hover == Some(n) { K::CHover } else { K::CShelf }), c(K::CControl)),
                };
                canvas.round(r, round, fill);
                canvas.outline(r, round, v(K::Border), line);
            } else if self.hover == Some(n) {
                canvas.round(r, round, c(K::CHover));
            }
            l += r.left + side_of(i, pad);
            let mid = size.bottom / 2;
            if let Some(rgb) = i.swatch {
                let b = rect(l, (size.bottom - art) / 2, art, art);
                canvas.round(b, round.min(art / 4), rgb);
                canvas.outline(b, round.min(art / 4), self.px(1), c(K::CControl));
            }
            if !i.icon.is_empty() {
                canvas.icon(i.icon, l, (size.bottom - art) / 2, art, c(i.color));
                l += art + gap;
            }
            let end = r.right - pad / 2;
            canvas.text(0, &i.text, RECT { left: l, right: end, top: mid, bottom: mid }, c(K::CText));
            if !i.small.is_empty() {
                l += canvas.width(0, &i.text).max(canvas.width(0, i.room)) + gap;
                canvas.text(1, &i.small, RECT { left: l, right: end, top: mid, bottom: mid }, c(K::CLabel));
            }
            self.places.push(r);
        }
        layer::show(self.hwnd, &canvas, None, canvas.w, canvas.h);
        self.canvas = Some(canvas);
    }

    /// The item at a place, or the nearest one when small items have a larger touch area.
    fn at(&self, x: i32) -> Option<usize> {
        let touch = self.px(self.looks.all().get(K::TouchSize));
        self.places.iter().position(|r| (r.left..r.right).contains(&x)).or_else(|| {
            let far = |r: &RECT| { let d = (r.left - x).max(x - r.right + 1); (d <= (touch - (r.right - r.left)) / 2).then_some(d) };
            self.places.iter().enumerate().filter_map(|(n, r)| Some((far(r)?, n))).min().map(|f| f.1)
        })
    }

    /// Shows new values everywhere. Until a change is `done`, nothing is saved and other windows aren't moved.
    pub fn looks_changed(&mut self, done: bool) {
        self.canvas = None;
        self.place(done);
        self.reshape_popup();
        if done {
            if !save("looks.json", &self.looks.json()) { self.say("Looks not saved".into()) }
            self.look_time = look_time();
        }
        self.draw_editor();
    }

    /// Reads the look file at start.
    fn load_look(&mut self) {
        self.look_time = look_time();
        let text = load("looks.json");
        if !text.is_empty() { self.read_look(&text) }
    }

    fn read_look(&mut self, text: &str) {
        let mut new = Looks::default();
        match new.read(text) {
            Ok(bad) => {
                self.looks = new;
                if let Some(b) = bad.first() { self.say_for(format!("looks.json: skipped {b}"), 8000) }
                self.look_notes = bad.into_iter().map(|b| format!("Skipped {b}")).collect();
            }
            // Kept beside it, because the next change made in the dock would write over it.
            Err(why) => {
                save("looks-not-read.json", text);
                self.say_for(format!("looks.json not read, {why}"), 8000);
                self.look_notes = vec![format!("looks.json was not read, {why}. A copy is in looks-not-read.json.")];
            }
        }
    }

    /// Takes over changes made to the look file with another program.
    fn watch_look(&mut self) {
        let now = look_time();
        if now.is_none() || now == self.look_time { return }
        self.look_time = now;
        let text = load("looks.json");
        if text.is_empty() { return } // still being written
        self.remember();
        self.read_look(&text);
        self.canvas = None;
        self.place(true);
        self.reshape_popup();
        self.draw_editor();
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

    pub fn say(&mut self, s: String) { self.say_for(s, 1500) }

    fn say_for(&mut self, s: String, ms: u32) {
        self.notice = Some(s);
        unsafe { SetTimer(Some(self.hwnd), NOTICE, ms, None); }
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
        let whole = self.looks.all().get(K::Slide);
        let step = if self.cfg.animate && wanted.as_bool() && whole > 0 { (now - self.grown_at) as f32 / whole as f32 } else { 1.0 };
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
            News::Import(p) => self.import_look(&p),
            News::Export(p) => self.export_look(&p),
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
        let l = self.looks.all();
        let v = |k: K| self.px(l.get(k));
        let pad = v(K::ButtonPad);
        let (w, h) = ((bar.width(0, &s) + pad * 2 + 2).min(self.px(420).max(bar.width(0, "Copy")  * 12)), bar.height(0) + pad);
        let Some(c) = Canvas::new(w, h, self.dpi, &l.font, &[(l.get(K::TextBar), l.get(K::WeightNormal))]) else { return };
        c.ground(rect(0, 0, w, h), v(K::RoundButton), l.colour(K::CPopup), v(K::Border), l.colour(K::CBorder));
        c.text(0, &s, rect(pad, 0, w - pad - pad / 2, h), l.colour(K::CText));
        unsafe {
            let mut top = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut top);
            let x = (top.left + (r.left + r.right - w) / 2).clamp(top.left + 2, (top.right - w - 2).max(top.left + 2));
            let Ok(module) = GetModuleHandleW(None) else { return };
            let Ok(hwnd) = CreateWindowExW(layer::STYLE | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("LightDockShadow"), None, WS_POPUP, x, top.bottom + self.px(4), w, h, None, None, Some(module.into()), None) else { return };
            layer::show(hwnd, &c, None, w, h);
            self.hint = Some(hwnd);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    /// The screen or what other programs reserve changed: everything finds its place again.
    fn replace(&mut self) {
        self.place(true);
        self.reshape_popup();
        self.draw_editor();
    }

    /// Reserves a strip along the top edge, the way the taskbar does along the bottom, and puts the bar in it.
    /// Without `reserve` only the bar itself changes, so other windows don't jump while a slider moves.
    fn place(&mut self, reserve: bool) {
        let l = self.looks.all();
        unsafe {
            self.dpi = GetDpiForWindow(self.hwnd).max(96);
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTOPRIMARY), &mut m);
            let float = |k: K| if l.on(K::BarFloat) { self.px(l.get(k)) } else { 0 };
            let (h, side, above, below) = (self.px(l.get(K::BarHeight)), float(K::BarSides), float(K::BarTop), float(K::BarBottom));
            let mut d = bar(self.hwnd);
            d.uEdge = ABE_TOP;
            d.rc = m.rcMonitor;
            d.rc.bottom = d.rc.top + h + above + below;
            if reserve {
                SHAppBarMessage(ABM_QUERYPOS, &mut d);
                d.rc.bottom = d.rc.top + h + above + below;
                SHAppBarMessage(ABM_SETPOS, &mut d);
            } else {
                let mut now = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut now);
                d.rc.top = now.top - self.above;
            }
            self.above = above;
            let side = side.min((d.rc.right - d.rc.left) / 3);
            let r = rect(d.rc.left + side, d.rc.top + above, d.rc.right - d.rc.left - side * 2, h);
            let _ = MoveWindow(self.hwnd, r.left, r.top, r.right - r.left, h, false);
            if self.bar_shadow.as_ref().is_none_or(|s| s.0 != r) || !reserve || self.canvas.is_none() {
                self.bar_shadow = Shadow::around(Some(self.hwnd), r, self.px(l.get(K::RoundBar)), self.px(l.get(K::ShadowBar)), l.colour(K::CShadow)).map(|s| (r, s));
            }
            layer::glass(self.hwnd, l.on(K::Glass), l.get(K::RoundBar) > 0);
        }
        self.canvas = None;
        self.refresh(true);
    }
}

fn look_time() -> Option<SystemTime> { std::fs::metadata(saved("looks.json")?).ok()?.modified().ok() }

fn bar(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: APPBAR, ..Default::default() }
}

/// Runs `f` on the app, unless the app is already busy (a message sent by our own call).
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Called by the picker once its overlay is gone.
pub fn picked(p: Picked) {
    with(|a| match p {
        Picked::Colour(c) => {
            if a.picked_for_look(c) { return }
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
    if let Some(h) = with(|a| {
        unsafe { let _ = KillTimer(Some(a.hwnd), HINT); }
        a.hint.take()
    }).flatten() { unsafe { let _ = DestroyWindow(h); } }
}

fn recent_menu(id: Id, n: usize) {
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
    let pick = choose(&list);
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
    if let Some(What::Recent(id, n)) = what { return recent_menu(id, n) }
    let mut list = Vec::new();
    if let Some(What::Item(id)) = what { list.push((1, format!("Hide {}", kind(id).name))) }
    list.extend([(2, "Dock settings".into()), (4, "Looks".into()), (3, "Close the dock".into())]);
    match (choose(&list), what) {
        (1, Some(What::Item(id))) => { with(|a| { a.cfg.slot(id).on = false; a.changed(); a.draw_popup(); }); }
        (2, _) => popup::open(View::Settings),
        (4, _) => popup::open(View::Looks),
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
            ABN_POSCHANGED => { with(|a| a.replace()); }
            _ => {}
        },
        WM_DISPLAYCHANGE | WM_DPICHANGED => { with(|a| a.replace()); }
        // The way back from a look that can't be read.
        WM_HOTKEY => { with(|a| { a.remember(); a.looks = Looks::default(); a.look_notes.clear(); a.looks_changed(true); a.say("Normal look is back".into()); }); }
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
            Some(What::Item(Id::Pixels)) => {
                popup::close();
                if pixels::open().is_none() { with(|a| a.say("The screen can't be read".into())); }
            }
            Some(What::Recent(id, n)) => { with(|a| a.copy_recent(id, n)); }
            Some(What::Item(id)) => { with(|a| a.click(id)); }
            None => {}
        },
        WM_RBUTTONUP => { drop_hint(); menu(hwnd, x) }
        WM_DESTROY => unsafe {
            popup::close();
            editor::close();
            pick::close();
            pixels::close();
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
        layer::register(module.into());
        menu::register(module.into(), class.hCursor);
        pick::register(module.into());
        pixels::register(module.into());
        ruler::register(module.into());
        popup::register(module.into(), class.hCursor);
        let hwnd = CreateWindowExW(layer::STYLE | WS_EX_NOACTIVATE, w!("LightDock"), w!("Light dock"), WS_POPUP, 0, 0, 100, 25, None, None, Some(module.into()), None)?;

        let mut app = App {
            hwnd, cfg: Config::parse(&load("settings.txt")), shelf: Shelf::parse(&load("shelf.txt")), popup: None, editor: None, looks: Looks::default(), undo: Vec::new(), look_notes: Vec::new(), look_time: None, bar_shadow: None, sending: false,
            reader: read::Reader::new(), need: read::Need::default(), detail: Default::default(), recent: Recent::parse(&load("colours.txt")), speed: Speed::default(), hint: None, mic: mic::Mic::open(hwnd, MIC).ok(), awake: false, paused: 0, hover: None, notice: None,
            wanted: Vec::new(), shown: Vec::new(), places: Vec::new(), middle: (0, 0), drag: None, grown: 0.0, grown_at: 0, canvas: None, above: 0, dpi: 96,
        };
        app.reader.battery();
        app.read();
        SHAppBarMessage(ABM_NEW, &mut bar(hwnd));
        APP.with(|a| *a.borrow_mut() = Some(app));
        with(|a| { a.load_look(); a.place(true); a.timer(); a.keep_charge_limit(); });
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = drag::accept(hwnd, BarDrops);
        let _ = RegisterHotKey(Some(hwnd), 1, MOD_CONTROL | MOD_ALT, VK_HOME.0 as u32);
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
