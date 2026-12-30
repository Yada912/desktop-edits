//! The Looks window: a quick page with one size slider, and a page with every value. The dock and the
//! window beside it change while a control moves; this window itself waits until the control is let go.
use crate::looks::{between, from_hsv, hex, hsv, unhex, Kind, Look, Looks, Preset, Win, GROUPS, KEYS, K, PRESETS, WINS};
use crate::popup::{self, key, track, Act, Pen, Popup, View, HEAD, I_MINUS, I_PLUS, NORMAL, SMALL};
use crate::store::Thing;
use crate::config::Id;
use crate::draw::rect;
use crate::{drag, helper, with, App, NEWS, WM_MOUSELEAVE};
use windows::Win32::Foundation::*;
use windows::Win32::System::Ole::{OleGetClipboard, RevokeDragDrop};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const I_BACK: &str = "8 5 4 9 8 13;4 9 15 9 18.5 10.5 20 14 18.5 17.5 15 19 9 19";

/// What can be clicked or dragged here.
#[derive(Clone, Copy, PartialEq)]
pub enum Do {
    Page(bool), For(Option<Win>), See(View), Preset(Preset),
    Size, Clear, Value(K), Hsv(u8), Solid(K),
    Step(K, i32), Switch(K), Touch, Colour(K), Pick, Type(Field), Reset(K), ResetGroup(usize), ResetAll, Undo, Import, Export,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Field { Find, Number(K), Hex(K), Font }

pub struct Editor {
    pub p: Popup,
    everything: bool,
    win: Option<Win>,
    find: String,
    /// The box being typed in.
    field: Option<(Field, String)>,
    /// The colour whose controls are open, and its hue, saturation and brightness. They are kept here because grey has no hue of its own.
    open: Option<K>,
    hsv: (i32, i32, i32),
    /// Where each slider's track is, for dragging.
    tracks: Vec<(i32, i32, Do)>,
    drag: Option<Do>,
    down: Option<Act>,
}

/// This window stays usable whatever the values are, or there would be no way back.
/// `solid` is for when it lies over another window of ours, which would show through and mix with it.
fn safe(l: &Look, solid: bool) -> Look {
    let mut s = Looks::default();
    let normal = s.all().clone();
    for k in KEYS { s.set(None, *k, l.get(*k)) }
    let at_least = [(K::PopHeader, l.get(K::ButtonH) + 6), (K::PopFooter, l.get(K::ButtonH) + 6), (K::SetW, 420), (K::SetH, 320), (K::PopRow, l.get(K::ButtonH) + 2), (K::TextNormal, 9), (K::TextValue, 9), (K::TextLabel, 8), (K::PopLeft, 4), (K::PopRight, 8), (K::CheckSize, 10)];
    for (k, v) in at_least { if s.all().get(k) < v { s.set(None, k, v) } }
    for (k, v) in [(K::TextNormal, 22), (K::TextValue, 26), (K::TextLabel, 20), (K::ButtonPad, 24), (K::IconGap, 16), (K::PopLeft, 60), (K::PopRight, 60), (K::PopHeader, 120), (K::PopFooter, 120)] { if s.all().get(k) > v { s.set(None, k, v) } }
    let light = |c: u32| (c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255);
    let clear = |k: K| l.colour(k) >> 24 > 150;
    if light(l.colour(K::CText)).abs_diff(light(l.colour(K::CPopup))) < 700 || clear(K::CText) {
        let mut b = Looks::default();
        for k in KEYS { b.set(None, *k, if k.def().kind == Kind::Colour { normal.get(*k) } else { s.all().get(*k) }) }
        s = b;
    }
    let c = s.all().colour(K::CPopup);
    let most = if solid { 0 } else { 100 };
    if c >> 24 > most { s.set(None, K::CPopup, (c & 0xFFFFFF | most << 24) as i32) }
    let mut out = s.all().clone();
    out.font = l.font.clone();
    out
}

/// Long ranges get finer steps at their small end.
fn long(k: K) -> bool { k.def().most - k.def().least > 300 }

fn along(k: K, v: i32) -> f32 {
    let d = k.def();
    let t = (v - d.least) as f32 / (d.most - d.least) as f32;
    if long(k) { t.sqrt() } else { t }
}

fn value_at(k: K, t: f32) -> i32 {
    let d = k.def();
    d.least + ((if long(k) { t * t } else { t }) * (d.most - d.least) as f32).round() as i32
}

pub fn close() {
    if let Some(h) = with(|a| a.editor.as_ref().map(|e| e.p.hwnd)).flatten() { unsafe { let _ = DestroyWindow(h); } }
}

impl Editor {
    pub fn new(p: Popup) -> Editor {
        Editor { p, everything: false, win: None, find: String::new(), field: None, open: None, hsv: (0, 0, 0), tracks: Vec::new(), drag: None, down: None }
    }
}

impl Pen<'_> {
    /// A slider from `x` to `right`, with `t` from 0 to 1.
    fn slider(&mut self, tracks: &mut Vec<(i32, i32, Do)>, x: i32, right: i32, mid: i32, t: f32, act: Do) {
        let (knob, thin) = ((self.v(K::ButtonH) / 2).max(self.px(8)), self.px(4));
        let (from, to) = (x + knob / 2, right - knob / 2);
        let at = from + ((to - from) as f32 * t.clamp(0.0, 1.0)) as i32;
        let c = &self.p.canvas;
        c.round(rect(x, mid - thin / 2, right - x, thin), thin / 2, self.c(K::CButtonHover));
        c.round(rect(x, mid - thin / 2, at - x, thin), thin / 2, self.c(K::COn));
        let r = rect(at - knob / 2, mid - knob / 2, knob, knob);
        c.round(r, knob / 2, self.c(if self.p.hover == Some(Act::Edit(act)) { K::CText } else { K::COn }));
        let h = self.v(K::ButtonH);
        self.hit(rect(x, mid - h / 2, right - x, h), Act::Edit(act));
        tracks.push((from, to, act));
    }

    /// A box to type in. Returns where the next thing starts.
    fn typed(&mut self, x: i32, mid: i32, wide: i32, field: Field, text: &str, typing: Option<&str>, empty: &str) -> i32 {
        let h = self.v(K::ButtonH);
        let r = rect(x, mid - h / 2, wide, h);
        let line = if typing.is_some() { K::COn } else { K::CControl };
        self.p.canvas.outline(r, self.v(K::RoundButton), self.px(1), self.c(line));
        let pad = self.v(K::ButtonPad).min(self.px(10)) / 2 + 2;
        let s = typing.unwrap_or(text);
        if s.is_empty() { self.say(NORMAL, empty, x + pad, mid, r.right - pad, K::CLabel); }
        // While typing, the end is what must stay in sight.
        let mut from = 0;
        if typing.is_some() { while self.p.canvas.width(NORMAL, &s[from..]) > wide - pad * 2 - 2 { from += s[from..].chars().next().map_or(1, char::len_utf8) } }
        let w = self.say(NORMAL, &s[from..], x + pad, mid, r.right - pad / 2, K::CText);
        if typing.is_some() { self.p.canvas.fill(rect(x + pad + w + 1, mid - h * 3 / 10, self.px(1), h * 3 / 5), self.c(K::CText)) }
        self.hit(r, Act::Edit(Do::Type(field)));
        x + wide + self.v(K::ButtonGap)
    }

    fn swatch(&mut self, x: i32, mid: i32, colour: u32, act: Do) -> i32 {
        let h = self.v(K::ButtonH);
        let r = rect(x, mid - h / 2, h * 3 / 2, h);
        let q = self.v(K::RoundButton);
        // Two greys behind it show how see-through it is.
        self.p.canvas.round(r, q, 0x9A9A9A);
        self.p.canvas.fill(rect(x + h * 3 / 4, mid - h / 2 + q / 2, h * 3 / 4 - q / 2, h - q), 0x5A5A5A);
        self.p.canvas.round(r, q, colour);
        self.p.canvas.outline(r, q, self.px(1), self.c(if self.p.hover == Some(Act::Edit(act)) { K::COn } else { K::CControl }));
        self.hit(r, Act::Edit(act));
        r.right + self.v(K::ButtonGap)
    }

    /// The controls of the colour that is open, under its row.
    fn mixer(&mut self, e: &mut State, k: K, value: u32, from: i32, mid: &mut i32) {
        let (left, right) = self.sides();
        let names = ["Hue", "Saturation", "Brightness", "See-through"];
        let wide = names.iter().map(|n| self.p.canvas.width(SMALL, n)).max().unwrap_or(0) + self.v(K::ButtonPad);
        // The sliders start where the swatches do.
        let x = (from - wide).max(left);
        let digits = self.p.canvas.width(NORMAL, "100%") + self.v(K::ButtonPad);
        let see = (value >> 24) as i32;
        for (n, (v, most, unit)) in [(e.hsv.0, 360, "°"), (e.hsv.1, 100, "%"), (e.hsv.2, 100, "%"), ((see * 100 + 127) / 255, 100, "%")].into_iter().enumerate() {
            *mid += self.v(K::PopRow) * 3 / 4;
            self.say(SMALL, names[n], x, *mid, right, K::CLabel);
            let act = if n == 3 { Do::Solid(k) } else { Do::Hsv(n as u8) };
            self.slider(&mut e.tracks, x + wide, right - digits, *mid, v as f32 / most as f32, act);
            self.say(NORMAL, &format!("{v}{unit}"), right - digits + self.v(K::ButtonPad) / 2, *mid, right, K::CText);
        }
        *mid += self.v(K::PopRow);
        let mut at = x + wide;
        // On the other page the box is already beside the swatch.
        if !e.everything {
            let typing = e.typing(Field::Hex(k)).map(String::from);
            let room = self.p.canvas.width(NORMAL, "#DDDDDDDD") + self.v(K::ButtonPad) * 2;
            at = self.typed(at, *mid, room, Field::Hex(k), &hex(value), typing.as_deref(), "");
        }
        self.button_at(at, *mid, "Pick from the screen", false, true, Act::Edit(Do::Pick));
    }

    fn value_row(&mut self, e: &mut State, looks: &Looks, k: K, mid: &mut i32) {
        let (left, right) = self.sides();
        let d = k.def();
        let (v, own) = looks.get(e.win, k);
        let b = self.v(K::ButtonH);
        let controls = left + (right - left) * 43 / 100;
        self.p.canvas.text(NORMAL, d.name, rect(left, *mid, controls - left - self.v(K::ButtonPad), 0), if e.win.is_some() && !own { between(self.c(K::CText), self.c(K::CPopup), 0.35) } else { self.c(K::CText) });
        if looks.changed(e.win, k) { self.glyph(I_BACK, right - b, *mid, true, Act::Edit(Do::Reset(k))); }
        let end = right - b - self.v(K::ButtonGap);
        match d.kind {
            Kind::Switch => {
                self.tick(controls, *mid, v != 0);
                let r = RECT { left: controls - self.px(6), top: *mid - b / 2, right: controls + b * 2, bottom: *mid + b / 2 };
                self.hit(r, Act::Edit(Do::Switch(k)));
            }
            Kind::Colour => {
                let x = self.swatch(controls, *mid, v as u32, Do::Colour(k)) + self.v(K::ButtonGap);
                let wide = self.p.canvas.width(NORMAL, "#DDDDDDDD") + self.v(K::ButtonPad) * 2;
                let typing = e.typing(Field::Hex(k)).map(String::from);
                self.typed(x, *mid, wide.min(end - x), Field::Hex(k), &hex(v as u32), typing.as_deref(), "");
                if e.open == Some(k) { self.mixer(e, k, v as u32, controls, mid) }
            }
            _ => {
                let wide = self.p.canvas.width(NORMAL, "88888") + self.v(K::ButtonPad);
                let x = end - wide - b * 2 - self.v(K::ButtonGap);
                self.slider(&mut e.tracks, controls, x - self.v(K::ButtonPad), *mid, along(k, v), Do::Value(k));
                self.glyph(I_MINUS, x, *mid, v > d.least, Act::Edit(Do::Step(k, -1)));
                let typing = e.typing(Field::Number(k)).map(String::from);
                self.typed(x + b, *mid, wide, Field::Number(k), &v.to_string(), typing.as_deref(), "");
                self.glyph(I_PLUS, x + b + wide, *mid, v < d.most, Act::Edit(Do::Step(k, 1)));
            }
        }
    }

    fn quick(&mut self, e: &mut State, looks: &Looks, mid: &mut i32) {
        let ((left, right), row) = (self.sides(), self.v(K::PopRow));
        let names = ["Start from", "Size", "Transparency", "Colours", "Font", "Watch it on"];
        let x0 = left + names.iter().map(|n| self.p.canvas.width(NORMAL, n)).max().unwrap_or(0) + self.v(K::ButtonPad) * 2;
        let sizes = [(0, "Tiny"), (50, "Normal"), (100, "Spacious")];
        self.say(NORMAL, names[0], left, *mid, right, K::CLabel);
        let mut x = x0;
        for (p, name) in PRESETS {
            let need = self.button_width(name);
            self.wrap(&mut x, mid, x0, right, need);
            x = self.button_at(x, *mid, name, false, true, Act::Edit(Do::Preset(p)));
        }
        *mid += row + self.v(K::PopSection);
        self.say(NORMAL, names[1], left, *mid, right, K::CLabel);
        self.slider(&mut e.tracks, x0, right, *mid, looks.size_now() as f32 / 100.0, Do::Size);
        *mid += self.v(K::ButtonH) / 2 + self.p.canvas.height(SMALL) / 2;
        for (at, s) in sizes {
            let w = self.p.canvas.width(SMALL, s);
            let x = x0 + (right - x0 - w) * at / 100;
            self.say(SMALL, s, x, *mid, right + 2, K::CLabel);
        }
        *mid += row;
        self.say(NORMAL, names[2], left, *mid, right, K::CLabel);
        let digits = self.p.canvas.width(NORMAL, "100%") + self.v(K::ButtonPad);
        self.slider(&mut e.tracks, x0, right - digits, *mid, looks.clear_now() as f32 / 100.0, Do::Clear);
        self.say(NORMAL, &format!("{}%", looks.clear_now()), right - digits + self.v(K::ButtonPad) / 2, *mid, right, K::CText);
        *mid += row + self.v(K::PopSection);
        self.say(NORMAL, names[3], left, *mid, right, K::CLabel);
        x = x0;
        for (k, name) in [(K::CBar, "Bar"), (K::CPopup, "Windows"), (K::CTile, "Tiles"), (K::CText, "Text"), (K::CIcon, "Icons"), (K::COn, "Highlight"), (K::CHot, "Too hot")] {
            let need = self.v(K::ButtonH) * 3 / 2 + self.v(K::ButtonGap) + self.p.canvas.width(NORMAL, name);
            self.wrap(&mut x, mid, x0, right, need);
            x = self.swatch(x, *mid, looks.all().colour(k), Do::Colour(k));
            x += self.say(NORMAL, name, x, *mid, right, K::CText) + self.v(K::ButtonPad) * 2;
        }
        if let Some(k) = e.open { self.mixer(e, k, looks.all().colour(k), x0, mid) }
        *mid += row + self.v(K::PopSection);
        self.say(NORMAL, names[4], left, *mid, right, K::CLabel);
        let typing = e.typing(Field::Font).map(String::from);
        self.typed(x0, *mid, (right - x0).min(self.px(260)), Field::Font, &looks.all().font, typing.as_deref(), "A font on this laptop");
        *mid += row;
        x = x0;
        for (name, on, act) in [("Floating bar", looks.all().on(K::BarFloat), Do::Switch(K::BarFloat)), ("Frosted glass", looks.all().on(K::Glass), Do::Switch(K::Glass)), ("Larger touch area", looks.all().get(K::TouchSize) > 0, Do::Touch)] {
            let need = self.check_width(name);
            self.wrap(&mut x, mid, x0, right, need);
            x = self.check(x, *mid, name, on, Act::Edit(act));
        }
        *mid += row + self.v(K::PopSection);
        self.say(NORMAL, names[5], left, *mid, right, K::CLabel);
        x = x0;
        for (name, view) in [("Shelf", View::Shelf), ("CPU page", View::Page(Id::Cpu)), ("Temperatures", View::Page(Id::Temps)), ("Dock settings", View::Settings)] {
            let need = self.button_width(name);
            self.wrap(&mut x, mid, x0, right, need);
            x = self.button_at(x, *mid, name, e.seen == Some(view), true, Act::Edit(Do::See(view)));
        }
    }

    fn all_values(&mut self, e: &mut State, looks: &Looks, mid: &mut i32) {
        let ((left, right), row) = (self.sides(), self.v(K::PopRow));
        let typing = e.typing(Field::Find).map(String::from);
        let (find, wide) = (e.find.clone(), (right - left).min(self.px(230)));
        let mut x = self.typed(left, *mid, wide, Field::Find, &find, typing.as_deref(), "Find a value") + self.v(K::ButtonPad);
        let w = e.win;
        let all: Vec<(&str, bool, Act)> = [("All windows", None)].into_iter().chain(WINS.iter().map(|w| (w.2, Some(w.0)))).map(|(n, v)| (n, w == v, Act::Edit(Do::For(v)))).collect();
        self.choice(&mut x, mid, "Change", &all);
        let find = find.trim().to_lowercase();
        let mut any = false;
        for (n, (group, title)) in GROUPS.iter().enumerate() {
            let whole = title.to_lowercase().contains(&find);
            let rows: Vec<K> = KEYS.iter().copied().filter(|k| k.def().group == *group && (w.is_none() || k.per_window()) && (whole || k.def().name.to_lowercase().contains(&find))).collect();
            if rows.is_empty() { continue }
            any = true;
            *mid += row + self.v(K::PopSection);
            self.say(HEAD, title, left, *mid, right, K::CText);
            if rows.iter().any(|k| looks.changed(w, *k)) { self.button_before(right, *mid, "Reset group", true, Act::Edit(Do::ResetGroup(n))); }
            for k in rows {
                *mid += row;
                self.value_row(e, looks, k, mid);
            }
        }
        if !any { *mid += row; self.say(NORMAL, "No value with that name", left, *mid, right, K::CLabel); }
    }
}

/// What drawing needs of the editor, apart from its window.
struct State<'a> { everything: bool, win: Option<Win>, find: &'a String, field: &'a Option<(Field, String)>, open: Option<K>, hsv: (i32, i32, i32), tracks: Vec<(i32, i32, Do)>, seen: Option<View> }

impl State<'_> {
    fn typing(&self, f: Field) -> Option<&str> { self.field.as_ref().filter(|x| x.0 == f).map(|x| x.1.as_str()) }
}

impl App {
    pub fn draw_editor(&mut self) {
        let Some(mut e) = self.editor.take() else { return };
        let now = safe(self.looks.all(), false);
        let r = self.window_place(View::Looks, &now);
        let over = self.popup.as_ref().is_some_and(|p| p.place().left < r.right && p.place().top < r.bottom);
        let now = if over { safe(self.looks.all(), true) } else { now };
        // While a control is held, the window keeps its sizes so the control stays under the pointer.
        e.p.look = if e.drag.is_some() { e.p.look.with_colours(&now) } else { now };
        if e.drag.is_none() { self.shape(&mut e.p, None) }
        if let Some(k) = e.open {
            // Undo, a preset or typing may have changed the colour.
            let now = self.looks.get(if e.everything { e.win } else { None }, k).0 as u32;
            if from_hsv(e.hsv.0, e.hsv.1, e.hsv.2) != now & 0xFF_FFFF && hsv(now) != e.hsv { e.hsv = hsv(now) }
        }
        let mut s = State { everything: e.everything, win: e.win, find: &e.find, field: &e.field, open: e.open, hsv: e.hsv, tracks: Vec::new(), seen: self.popup.as_ref().map(|p| p.view()) };
        for _ in 0..2 {
            s.tracks.clear();
            let mut pen = Pen { p: &mut e.p, dpi: self.dpi as i32 };
            pen.begin();
            let start = pen.p.body.0 - pen.p.scroll;
            let row = pen.v(K::PopRow);
            let mut mid = start + pen.v(K::PopTop) + row / 2;
            let (left, right) = pen.sides();
            for n in self.look_notes.iter().take(6) {
                pen.say(SMALL, n, left, mid, right, K::CHot);
                mid += pen.p.canvas.height(SMALL) + 2;
            }
            if !self.look_notes.is_empty() { mid += row / 2 }
            if e.everything { pen.all_values(&mut s, &self.looks, &mut mid) } else { pen.quick(&mut s, &self.looks, &mut mid) }
            pen.p.tall = mid + row / 2 + pen.v(K::PopBottom) - start;
            let names = [("Export", Do::Export, true), ("Import", Do::Import, true), ("Reset all", Do::ResetAll, self.looks != Looks::default()), ("Undo", Do::Undo, !self.undo.is_empty())];
            let need = names.iter().map(|n| pen.button_width(n.0) + pen.v(K::ButtonGap) * 2).sum();
            pen.frame("Looks", "", "Ctrl+Alt+Home brings back the normal look.", need);
            let mut x = left + pen.p.canvas.width(crate::popup::TITLE, "Looks") + pen.v(K::ButtonPad) * 2;
            for (name, all) in [("Quick", false), ("Everything", true)] { x = pen.button_at(x, pen.p.body.0 / 2, name, e.everything == all, true, Act::Edit(Do::Page(all))) }
            let mut x = right;
            for (name, act, able) in names { x = pen.button_before(x, pen.foot(), name, able, Act::Edit(act)) }
            let most = (pen.p.tall - (pen.p.body.1 - pen.p.body.0)).max(0);
            if pen.p.scroll <= most { break }
            pen.p.scroll = most;
        }
        e.tracks = s.tracks;
        self.show(&mut e.p);
        self.editor = Some(e);
    }

    /// Call before a change, so that it can be undone.
    pub fn remember(&mut self) {
        if self.undo.last() != Some(&self.looks) { self.undo.push(self.looks.clone()) }
        if self.undo.len() > 50 { self.undo.remove(0); }
    }

    pub fn import_look(&mut self, path: &str) {
        let read = std::fs::metadata(path).ok().filter(|m| m.len() < 1 << 20).and_then(|_| std::fs::read(path).ok());
        let Some(b) = read else { return self.say("That file can't be read".into()) };
        self.remember();
        match self.looks.read(&String::from_utf8_lossy(&b)) {
            Ok(bad) => {
                self.looks_changed(true);
                self.say(if bad.is_empty() { "Look imported".into() } else { format!("Imported, but {} skipped", bad.len()) });
                self.look_notes = bad.into_iter().map(|b| format!("Skipped {b}")).collect();
            }
            Err(why) => { self.look_notes = vec![format!("Not imported: {why}")]; self.say("Look not imported".into()) }
        }
        self.draw_editor();
    }

    pub fn export_look(&mut self, path: &str) {
        let done = std::fs::write(path, self.looks.json()).is_ok();
        self.say(if done { "Look exported".into() } else { "Look not exported".into() });
    }

    /// Finishes typing. What can't be used is dropped, and the old value stays.
    fn typed(&mut self) {
        let Some((f, s)) = self.editor.as_mut().and_then(|e| e.field.take()) else { return };
        let win = self.editor.as_ref().filter(|e| e.everything).and_then(|e| e.win);
        let mut new = self.looks.clone();
        match f {
            Field::Find => {}
            Field::Number(k) => if let Ok(v) = s.trim().parse::<f64>() { new.set(win, k, v.round() as i32) },
            Field::Hex(k) => if let Some(c) = unhex(&s) { new.set(win, k, c as i32) },
            Field::Font => if !s.trim().is_empty() { new.set_font(&s) },
        }
        if new != self.looks { self.remember(); self.looks = new; self.looks_changed(true) }
    }

    /// Follows the pointer along the slider that is held.
    fn slide(&mut self, x: i32) {
        let Some(e) = &mut self.editor else { return };
        let Some(act) = e.drag else { return };
        let Some((from, to, _)) = e.tracks.iter().find(|t| t.2 == act).copied() else { return };
        let t = ((x - from) as f32 / (to - from).max(1) as f32).clamp(0.0, 1.0);
        let before = self.looks.clone();
        match act {
            Do::Size => {
                let v = (t * 100.0).round() as i32;
                // Normal is easy to land on.
                self.looks.size(if (47..=53).contains(&v) { 50 } else { v });
            }
            Do::Clear => self.looks.clear((t * 100.0).round() as i32),
            Do::Value(k) => self.looks.set(e.win, k, value_at(k, t)),
            Do::Hsv(n) => if let Some(k) = e.open {
                match n { 0 => e.hsv.0 = (t * 359.0) as i32, 1 => e.hsv.1 = (t * 100.0) as i32, _ => e.hsv.2 = (t * 100.0) as i32 }
                let win = if e.everything { e.win } else { None };
                let old = self.looks.get(win, k).0 as u32;
                self.looks.set(win, k, (old & 0xFF00_0000 | from_hsv(e.hsv.0, e.hsv.1, e.hsv.2)) as i32);
            },
            Do::Solid(k) => {
                let win = if e.everything { e.win } else { None };
                let old = self.looks.get(win, k).0 as u32;
                self.looks.set(win, k, (old & 0xFF_FFFF | ((t * 255.0) as u32) << 24) as i32);
            }
            _ => {}
        }
        if self.looks != before { self.looks_changed(false) }
    }

    fn edit(&mut self, act: Do) {
        let Some(e) = &mut self.editor else { return };
        let win = if e.everything { e.win } else { None };
        let mut new = self.looks.clone();
        match act {
            Do::Page(all) => (e.everything, e.p.scroll, e.open) = (all, 0, None),
            Do::For(w) => (e.win, e.open) = (w, None),
            Do::Type(f) => {
                let s = match f { Field::Find => e.find.clone(), Field::Number(k) => new.get(win, k).0.to_string(), Field::Hex(k) => hex(new.get(win, k).0 as u32), Field::Font => new.all().font.clone() };
                e.field = Some((f, s));
            }
            Do::Colour(k) => {
                e.open = if e.open == Some(k) { None } else { Some(k) };
                e.hsv = hsv(new.get(win, k).0 as u32);
            }
            Do::Preset(p) => new.preset(p),
            Do::Step(k, by) => {
                let by = by * if long(k) { 10 } else if k.def().most > 200 { 5 } else { 1 };
                let v = new.get(win, k).0 + by;
                new.set(win, k, v);
            }
            Do::Switch(k) => { let v = new.get(win, k).0; new.set(win, k, 1 - v) }
            Do::Touch => { let v = if new.all().get(K::TouchSize) > 0 { 0 } else { 40 }; new.set(None, K::TouchSize, v) }
            Do::Reset(k) => new.reset(win, k),
            Do::ResetGroup(n) => for k in KEYS { if k.def().group == GROUPS[n].0 { new.reset(win, *k) } },
            Do::ResetAll => new = Looks::default(),
            Do::Undo => {
                if let Some(l) = self.undo.pop() { self.looks = l; self.looks_changed(true) }
                return;
            }
            Do::Import => helper::pick_file(self.hwnd, NEWS, false),
            Do::Export => helper::pick_file(self.hwnd, NEWS, true),
            _ => {}
        }
        if new != self.looks {
            self.remember();
            if let (Some(e), Do::Reset(k)) = (&mut self.editor, act) { if e.open == Some(k) { e.hsv = hsv(new.get(win, k).0 as u32) } }
            self.looks = new;
            self.look_notes.clear();
            self.looks_changed(true);
        } else { self.draw_editor() }
    }

    /// A colour picked from the screen, for the colour that is open. False when it isn't for us.
    pub fn picked_for_look(&mut self, c: u32) -> bool {
        let Some(e) = self.editor.as_mut().filter(|e| e.down == Some(Act::Edit(Do::Pick))) else { return false };
        e.down = None;
        let Some(k) = e.open else { return false };
        e.hsv = hsv(c);
        let win = if e.everything { e.win } else { None };
        self.remember();
        let old = self.looks.get(win, k).0 as u32;
        self.looks.set(win, k, (old & 0xFF00_0000 | c) as i32);
        self.looks_changed(true);
        true
    }
}

/// A look file dropped on the window.
pub struct FileDrops;

impl drag::Drops for FileDrops {
    fn over(&self, _: i32, _: i32) -> bool { true }
    fn leave(&self) {}
    fn take(&self, things: Vec<Thing>) {
        with(|a| match things.iter().find_map(|t| match t { Thing::File(p) if p.to_lowercase().ends_with(".json") => Some(p.clone()), _ => None }) {
            Some(p) => a.import_look(&p),
            None => a.say("Drop a .json look here".into()),
        });
    }
}

/// Messages of the Looks window. It shares its window class with the others.
pub fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    let find = |a: &App| { let e = a.editor.as_ref()?; e.p.find(x, y, a.px(e.p.look.get(K::TouchSize))) };
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(hwnd); }
            with(|a| {
                let act = find(a);
                // A click anywhere else finishes typing, except on the box itself.
                if a.editor.as_ref().is_some_and(|e| e.field.as_ref().is_some_and(|f| act != Some(Act::Edit(Do::Type(f.0))))) { a.typed(); a.draw_editor() }
                let slides = matches!(act, Some(Act::Edit(Do::Size | Do::Clear | Do::Value(_) | Do::Hsv(_) | Do::Solid(_))));
                if slides { a.remember() }
                let Some(e) = &mut a.editor else { return };
                e.down = act;
                if let (true, Some(Act::Edit(d))) = (slides, act) { e.drag = Some(d); a.slide(x) }
            });
        }
        WM_MOUSEMOVE => { with(|a| {
            if a.editor.as_ref().is_some_and(|e| e.drag.is_some()) { return a.slide(x) }
            let h = find(a);
            let Some(e) = &mut a.editor else { return };
            if h != e.p.hover {
                if e.p.hover.is_none() { track(hwnd) }
                e.p.hover = h;
                a.draw_editor();
            }
        }); }
        WM_LBUTTONUP => {
            let act = with(|a| {
                let now = find(a);
                let e = a.editor.as_mut()?;
                if e.drag.take().is_some() {
                    if a.undo.last() == Some(&a.looks) { a.undo.pop(); }
                    a.looks_changed(true);
                    return None;
                }
                e.down.filter(|d| now == Some(*d))
            }).flatten();
            unsafe { let _ = ReleaseCapture(); }
            match act {
                Some(Act::Close) => close(),
                Some(Act::Edit(Do::See(v))) => popup::open(v),
                Some(Act::Edit(Do::Pick)) => { if crate::pick::open(crate::pick::Tool::Colour).is_none() { with(|a| a.say("The screen can't be read".into())); } }
                Some(Act::Edit(d)) => { with(|a| a.edit(d)); }
                _ => {}
            }
        }
        WM_CAPTURECHANGED => { with(|a| if a.editor.as_mut().is_some_and(|e| e.drag.take().is_some()) { a.looks_changed(true) }); }
        WM_MOUSELEAVE => { with(|a| { if let Some(e) = &mut a.editor { e.p.hover = None } a.draw_editor(); }); }
        WM_MOUSEWHEEL => { with(|a| {
            if let Some(e) = a.editor.as_mut().filter(|e| e.drag.is_none()) {
                let step = -((wp.0 >> 16) as i16 as i32) * (e.p.look.get(K::PopRow) * a.dpi as i32 / 48) / 120;
                e.p.scroll = (e.p.scroll + step).max(0);
            }
            a.draw_editor();
        }); }
        WM_CHAR => { with(|a| {
            let Some((f, s)) = a.editor.as_mut().and_then(|e| e.field.as_mut()) else { return };
            match char::from_u32(wp.0 as u32) {
                Some('\u{8}') => { s.pop(); }
                Some(c) if !c.is_control() && s.len() < 60 => s.push(c),
                _ => return,
            }
            let find = (*f == Field::Find).then(|| s.clone());
            if let (Some(t), Some(e)) = (find, &mut a.editor) { (e.find, e.p.scroll) = (t, 0) }
            a.draw_editor();
        }); }
        WM_KEYDOWN => {
            let k = VIRTUAL_KEY(wp.0 as u16);
            let typing = with(|a| a.editor.as_ref().is_some_and(|e| e.field.is_some())) == Some(true);
            match k {
                VK_ESCAPE if typing => { with(|a| { if let Some(e) = &mut a.editor { e.field = None } a.draw_editor(); }); }
                VK_ESCAPE => close(),
                VK_RETURN | VK_TAB if typing => { with(|a| { a.typed(); a.draw_editor(); }); }
                VK_Z if key(VK_CONTROL) && !typing => { with(|a| a.edit(Do::Undo)); }
                VK_V if key(VK_CONTROL) && typing => {
                    let t = unsafe { OleGetClipboard() }.ok().map(|d| drag::unpack(&d)).unwrap_or_default();
                    if let Some(Thing::Text(t)) = t.into_iter().next() {
                        with(|a| {
                            if let Some((_, s)) = a.editor.as_mut().and_then(|e| e.field.as_mut()) { *s = t.lines().next().unwrap_or("").chars().take(60).collect() }
                            a.draw_editor();
                        });
                    }
                }
                _ => {}
            }
        }
        WM_DESTROY => {
            unsafe { let _ = RevokeDragDrop(hwnd); }
            with(|a| { a.typed(); a.editor = None; a.look_notes.clear(); a.reshape_popup(); });
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
