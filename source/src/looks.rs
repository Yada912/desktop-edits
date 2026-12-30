//! How everything looks: each size, gap, colour and corner, its limits, the ready-made looks, and the
//! JSON file they are kept in. Plain data with no Windows calls.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Pixels at normal display scale.
    Px,
    /// A plain number: a count, a font weight, a percentage or milliseconds.
    Number,
    Switch,
    /// 0xTTRRGGBB, where TT is how see-through it is: 0 is solid, 255 can't be seen.
    Colour,
}

/// One value that can be changed. For colours `tiny` holds the light look, and the limits are unused.
pub struct Def { pub group: &'static str, pub key: &'static str, pub name: &'static str, pub kind: Kind, pub least: i32, pub most: i32, pub tiny: i32, pub normal: i32, pub roomy: i32 }

macro_rules! looks {
    ($($group:ident $title:literal { $($id:ident $key:ident $name:literal $kind:ident $least:literal $most:literal : $tiny:literal $normal:literal $roomy:literal;)* })*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum K { $($($id,)*)* }
        pub const KEYS: &[K] = &[$($(K::$id,)*)*];
        /// In the same order as `K`, so a key's number is its place here.
        pub const DEFS: &[Def] = &[$($(Def { group: stringify!($group), key: stringify!($key), name: $name, kind: Kind::$kind, least: $least, most: $most, tiny: $tiny, normal: $normal, roomy: $roomy },)*)*];
        pub const GROUPS: &[(&str, &str)] = &[$((stringify!($group), $title),)*];
    };
}

// Names in the first two columns of text are the ones in the JSON file. Never change one that has shipped.
looks! {
    bar "Bar" {
        BarHeight height "Height" Px 16 80 : 18 25 46;
        BarPad padding "Space inside each item" Px 0 40 : 4 8 15;
        BarGap gap "Gap between items" Px 0 60 : 0 0 5;
        BarEdge ends "Space at both ends" Px 0 200 : 1 4 12;
        BarInset inset "Space above and below items" Px 0 20 : 0 1 4;
        BarFloat floating "Floating" Switch 0 1 : 0 0 0;
        BarSides margin_sides "Margin at the sides, when floating" Px 0 800 : 4 10 20;
        BarTop margin_top "Margin above, when floating" Px 0 80 : 2 5 10;
        BarBottom margin_bottom "Margin below, when floating" Px 0 80 : 2 5 10;
    }
    text "Text" {
        TextBar bar "Bar" Px 7 40 : 10 12 17;
        TextBarSmall bar_small "Bar, small" Px 7 40 : 8 10 13;
        TextLabel labels "Labels" Px 7 40 : 9 13 16;
        TextNormal normal "Normal" Px 7 40 : 10 14 18;
        TextValue values "Values and headings" Px 7 40 : 10 14 20;
        TextTitle titles "Titles" Px 7 40 : 11 18 28;
        TextMarks marks "Ruler numbers" Px 7 40 : 8 10 13;
        WeightNormal weight "Weight" Number 100 900 : 400 400 400;
        WeightStrong strong_weight "Weight of values and titles" Number 100 900 : 600 600 600;
    }
    icons "Icons" {
        IconBar bar "On the bar" Px 8 48 : 12 16 24;
        IconPopup popup "In windows" Px 8 48 : 11 16 22;
        IconTile tile "On Shelf tiles" Px 8 48 : 12 24 40;
        IconLine thickness "Line thickness, %" Number 30 300 : 100 100 100;
        IconGap gap "Gap to the text" Px 0 40 : 3 7 11;
    }
    popup "Windows" {
        PopDistance distance "Distance from the bar" Px 0 400 : 2 8 16;
        PopSide side_distance "Distance from the screen's side" Px 0 800 : 2 10 24;
        PopLeft padding_left "Padding left" Px 0 160 : 6 20 36;
        PopTop padding_top "Padding top" Px 0 160 : 4 14 28;
        PopRight padding_right "Padding right" Px 0 160 : 6 20 36;
        PopBottom padding_bottom "Padding bottom" Px 0 160 : 4 14 28;
        PopHeader header "Title strip height" Px 0 200 : 22 56 84;
        PopFooter footer "Bottom strip height" Px 0 200 : 22 52 76;
        PopSection section_gap "Gap between sections" Px 0 120 : 3 10 26;
        PopRow row "Height of rows with controls" Px 12 120 : 18 38 58;
        PopRowTall row_tall "Height of rows with two lines" Px 12 160 : 16 46 70;
    }
    size "Window sizes" {
        ShelfW shelf_width "Shelf width" Px 160 8000 : 320 760 1080;
        ShelfH shelf_height "Shelf height" Px 80 8000 : 220 500 760;
        PageW pages_width "Pages width" Px 160 8000 : 330 590 820;
        PageH pages_height "Pages height, at most" Px 80 8000 : 460 760 1100;
        SetW settings_width "Settings width" Px 160 8000 : 500 800 1120;
        SetH settings_height "Settings height" Px 80 8000 : 420 640 900;
    }
    shelf "Shelf" {
        TileW tile_width "Tile width, at least" Px 40 800 : 68 124 200;
        TileH tile_height "Tile height" Px 14 800 : 52 128 212;
        TilePad tile_padding "Space inside tiles" Px 0 80 : 4 12 20;
        TileGap tile_gap "Gap between tiles" Px 0 120 : 3 14 24;
        TileRow per_row "Tiles per row, 0 fits as many as it can" Number 0 20 : 0 0 0;
        TileIcon show_icon "Show the icon" Switch 0 1 : 1 1 1;
        TileName show_name "Show the name" Switch 0 1 : 1 1 1;
        TileType show_type "Show the type" Switch 0 1 : 0 1 1;
        TileTick show_checkbox "Show the checkbox" Switch 0 1 : 1 1 1;
        TileClose show_remove "Show the remove button" Switch 0 1 : 1 1 1;
    }
    pages "Reading pages" {
        GraphH graph "Graph height, 0 hides it" Px 0 400 : 36 110 200;
        GraphLine graph_line "Graph line thickness" Px 1 12 : 1 2 3;
        FactCols columns "Columns of details" Number 1 8 : 4 4 4;
        ShowFacts show_details "Show details" Switch 0 1 : 1 1 1;
        ShowTemps show_temperature "Show temperature" Switch 0 1 : 1 1 1;
        ShowApps show_programs "Show programs using the most" Switch 0 1 : 1 1 1;
    }
    buttons "Buttons and checkboxes" {
        ButtonH height "Button height" Px 14 64 : 16 30 46;
        ButtonPad padding "Space inside buttons" Px 0 60 : 5 10 20;
        ButtonGap gap "Gap between buttons" Px 0 60 : 2 4 10;
        CheckSize checkbox "Checkbox size" Px 8 48 : 11 16 24;
        TouchSize touch "Touch area, at least" Px 0 96 : 0 0 0;
    }
    edges "Edges" {
        RoundBar bar "Bar corners" Px 0 40 : 0 0 0;
        RoundItem bar_items "Corners of items on the bar" Px 0 40 : 2 4 9;
        RoundPopup popup "Window corners" Px 0 40 : 3 8 18;
        RoundTile tile "Tile corners" Px 0 40 : 2 6 14;
        RoundButton button "Button corners" Px 0 40 : 2 5 12;
        RoundCheck checkbox "Checkbox corners" Px 0 40 : 2 3 6;
        Border border "Border thickness" Px 0 12 : 1 1 1;
        ShadowBar bar_shadow "Bar shadow" Px 0 40 : 0 0 0;
        ShadowPopup popup_shadow "Window shadow" Px 0 40 : 6 14 28;
    }
    colours "Colours" {
        CBar bar "Bar" Colour 0 0 : 0xF3F5F8 0x202226 0;
        CPopup popup "Windows" Colour 0 0 : 0xFFFFFF 0x26292F 0;
        CTile tile "Tiles" Colour 0 0 : 0xE9EDF2 0x343941 0;
        CTileHover tile_hover "Tile under the pointer" Colour 0 0 : 0xDCE2EA 0x3E444D 0;
        CTileOn tile_selected "Selected tile" Colour 0 0 : 0xCFE4F8 0x2C5478 0;
        CShelf shelf "Shelf on the bar" Colour 0 0 : 0xFFFFFF 0x2A2C30 0;
        CHover hover "Under the pointer" Colour 0 0 : 0xDFE4EB 0x34373C 0;
        CButton button "Buttons" Colour 0 0 : 0xE3E8EE 0x3A3D43 0;
        CButtonHover button_hover "Button under the pointer" Colour 0 0 : 0xD3DAE3 0x4A4E55 0;
        CButtonOn button_selected "Selected button" Colour 0 0 : 0xA9D0F5 0x2F6DA3 0;
        CBorder border "Borders" Colour 0 0 : 0xB4BDC9 0x4A4F59 0;
        CControl control_border "Checkbox and Shelf borders" Colour 0 0 : 0x6F7A88 0x838B98 0;
        CLine line "Dividing lines" Colour 0 0 : 0xD8DEE6 0x3B4049 0;
        CText text "Text" Colour 0 0 : 0x181B20 0xF2F4F7 0;
        CLabel label "Labels" Colour 0 0 : 0x4C5665 0xB6BEC9 0;
        CIcon icon "Icons" Colour 0 0 : 0x343C47 0xD6DAE0 0;
        COn highlight "Highlight" Colour 0 0 : 0x1B6FC2 0x8CC8FF 0;
        COff muted "Microphone muted" Colour 0 0 : 0xC23B2A 0xFF9A8C 0;
        CHot warning "Too hot" Colour 0 0 : 0xB85C00 0xFFAB5E 0;
        CRuler ruler "Ruler edge" Colour 0 0 : 0xE3E8EE 0x31353C 0;
        CPixels pixel_ruler "Pixel ruler lines" Colour 0 0 : 0xFF4500 0xFF4500 0;
        CShadow shadow "Shadow" Colour 0 0 : 0x7F000000 0x60000000 0;
    }
    effects "Effects" {
        Glass frosted_glass "Frosted glass" Switch 0 1 : 0 0 0;
        Slide animation "Shelf opening time, ms" Number 0 2000 : 300 300 300;
    }
}

impl K {
    pub fn def(self) -> &'static Def { &DEFS[self as usize] }
    /// Whether one window can have its own value. The bar and the window sizes belong to one thing only.
    pub fn per_window(self) -> bool { !matches!(self.def().group, "bar" | "size" | "effects") && !matches!(self, K::TextBar | K::TextBarSmall | K::TextMarks | K::IconBar | K::RoundBar | K::RoundItem | K::ShadowBar | K::CBar | K::CShelf | K::CRuler | K::CPixels) }
}

/// The windows that can have values of their own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Win { Shelf, Pages, Settings }
pub const WINS: [(Win, &str, &str); 3] = [(Win::Shelf, "shelf", "Shelf"), (Win::Pages, "pages", "Pages"), (Win::Settings, "settings", "Settings")];

/// Mixes two colours, see-through part included: 0 gives `a`, 1 gives `b`.
pub fn between(a: u32, b: u32, t: f32) -> u32 {
    let c = |s: u32| ((a >> s & 255) as f32 * (1.0 - t) + (b >> s & 255) as f32 * t).round() as u32;
    c(24) << 24 | c(16) << 16 | c(8) << 8 | c(0)
}

/// The values one window uses.
#[derive(Clone, PartialEq, Debug)]
pub struct Look { v: Vec<i32>, pub font: String }

impl Look {
    pub fn get(&self, k: K) -> i32 { self.v[k as usize] }
    pub fn on(&self, k: K) -> bool { self.get(k) != 0 }
    pub fn colour(&self, k: K) -> u32 { self.get(k) as u32 }
    /// Text that can't be used now, or is hidden.
    pub fn faint(&self) -> u32 { between(self.colour(K::CText), self.colour(K::CPopup), 0.55) }
    /// The same look with another's colours. For a window that must keep its shape while it is being used.
    pub fn with_colours(&self, of: &Look) -> Look {
        let mut l = self.clone();
        for k in KEYS { if k.def().kind == Kind::Colour { l.v[*k as usize] = of.get(*k) } }
        l
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Looks {
    all: Look,
    /// Values that only one window uses.
    only: Vec<(Win, K, i32)>,
}

impl Default for Looks {
    fn default() -> Self { Looks { all: Look { v: DEFS.iter().map(|d| d.normal).collect(), font: "Segoe UI".into() }, only: Vec::new() } }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Preset { Tiny, Normal, Spacious, Dark, Light, Clear }
pub const PRESETS: [(Preset, &str); 6] = [(Preset::Tiny, "Tiny"), (Preset::Normal, "Normal"), (Preset::Spacious, "Spacious"), (Preset::Dark, "Dark"), (Preset::Light, "Light"), (Preset::Clear, "Clear")];

/// The colours behind things, which the one transparency control moves together.
const GROUND: [K; 8] = [K::CBar, K::CPopup, K::CTile, K::CTileHover, K::CTileOn, K::CShelf, K::CButton, K::CHover];

/// Values the size slider moves: everything measured in pixels, except choices that are not about size.
fn sized(k: K) -> bool { k.def().kind == Kind::Px && !matches!(k, K::Border | K::RoundBar | K::ShadowBar | K::TouchSize) }

impl Looks {
    pub fn all(&self) -> &Look { &self.all }
    pub fn look(&self, w: Win) -> Look {
        let mut l = self.all.clone();
        for (_, k, v) in self.only.iter().filter(|o| o.0 == w) { l.v[*k as usize] = *v }
        l
    }
    /// The value in use, and whether it is this window's own.
    pub fn get(&self, w: Option<Win>, k: K) -> (i32, bool) {
        match self.only.iter().find(|o| Some(o.0) == w && o.1 == k) { Some(o) => (o.2, true), None => (self.all.get(k), false) }
    }
    /// Sets a value, kept inside its limits.
    pub fn set(&mut self, w: Option<Win>, k: K, v: i32) {
        let d = k.def();
        let v = if d.kind == Kind::Colour { v } else { v.clamp(d.least, d.most) };
        match w {
            None => self.all.v[k as usize] = v,
            Some(_) if !k.per_window() => {}
            Some(w) => match self.only.iter_mut().find(|o| o.0 == w && o.1 == k) { Some(o) => o.2 = v, None => self.only.push((w, k, v)) },
        }
    }
    pub fn set_font(&mut self, name: &str) { self.all.font = name.trim().chars().take(31).collect() }
    /// Back to normal, or for one window back to what the others use.
    pub fn reset(&mut self, w: Option<Win>, k: K) {
        match w { None => self.all.v[k as usize] = k.def().normal, Some(w) => self.only.retain(|o| !(o.0 == w && o.1 == k)) }
    }
    pub fn changed(&self, w: Option<Win>, k: K) -> bool {
        if w.is_some() { self.get(w, k).1 } else { self.all.get(k) != k.def().normal }
    }

    /// 0 is tiny, 50 normal and 100 spacious; everything in between is in proportion.
    pub fn size(&mut self, at: i32) {
        for k in KEYS.iter().filter(|k| sized(**k)) {
            let d = k.def();
            let (a, b, t) = if at < 50 { (d.tiny, d.normal, at) } else { (d.normal, d.roomy, at - 50) };
            self.all.v[*k as usize] = a + ((b - a) as f32 * t as f32 / 50.0).round() as i32;
        }
        self.only.retain(|o| !sized(o.1));
    }
    /// Where the size slider stands: the place whose values are nearest to these.
    pub fn size_now(&self) -> i32 {
        let k = K::PopHeader; // the value with the finest steps for its range
        let (v, d) = (self.all.get(k), k.def());
        if v < d.normal { ((v - d.tiny) * 50 / (d.normal - d.tiny)).max(0) } else { (50 + (v - d.normal) * 50 / (d.roomy - d.normal)).min(100) }
    }

    /// How see-through the backgrounds are, 0 to 100.
    pub fn clear(&mut self, percent: i32) {
        let t = (percent.clamp(0, 100) * 255 / 100) as u32;
        for k in GROUND { let c = self.all.colour(k); self.all.v[k as usize] = (c & 0xFFFFFF | t << 24) as i32 }
        self.only.retain(|o| !GROUND.contains(&o.1));
    }
    pub fn clear_now(&self) -> i32 { ((self.all.colour(K::CBar) >> 24) as i32 * 100 + 127) / 255 }

    pub fn preset(&mut self, p: Preset) {
        match p {
            Preset::Tiny => self.size(0),
            Preset::Normal => self.size(50),
            Preset::Spacious => self.size(100),
            Preset::Dark | Preset::Light | Preset::Clear => {
                for k in KEYS { let d = k.def(); if d.kind == Kind::Colour { self.all.v[*k as usize] = if p == Preset::Light { d.tiny } else { d.normal } } }
                self.only.retain(|o| o.1.def().kind != Kind::Colour);
                if p == Preset::Clear { self.clear(45) }
            }
        }
    }

    /// Every value as readable JSON.
    pub fn json(&self) -> String {
        let show = |k: K, v: i32| match k.def().kind { Kind::Colour => format!("\"{}\"", hex(v as u32)), Kind::Switch => (v != 0).to_string(), _ => v.to_string() };
        let mut t = String::from("{\n");
        for (g, _) in GROUPS {
            let mut lines: Vec<String> = KEYS.iter().filter(|k| k.def().group == *g).map(|k| format!("    \"{}\": {}", k.def().key, show(*k, self.all.get(*k)))).collect();
            if *g == "text" { lines.insert(0, format!("    \"font\": \"{}\"", self.all.font.replace('\\', "\\\\").replace('"', "\\\""))) }
            t += &format!("  \"{g}\": {{\n{}\n  }},\n", lines.join(",\n"));
        }
        // What only one window uses, grouped the same way.
        let mut wins = Vec::new();
        for (w, name, _) in WINS {
            let groups: Vec<String> = GROUPS.iter().filter_map(|(g, _)| {
                let v: Vec<String> = KEYS.iter().filter(|k| k.def().group == *g).filter_map(|k| self.only.iter().find(|o| o.0 == w && o.1 == *k)).map(|o| format!("\"{}\": {}", o.1.def().key, show(o.1, o.2))).collect();
                (!v.is_empty()).then(|| format!("      \"{g}\": {{ {} }}", v.join(", ")))
            }).collect();
            if !groups.is_empty() { wins.push(format!("    \"{name}\": {{\n{}\n    }}", groups.join(",\n"))) }
        }
        t + &if wins.is_empty() { "  \"only\": {}\n}\n".into() } else { format!("  \"only\": {{\n{}\n  }}\n}}\n", wins.join(",\n")) }
    }

    /// Changes only what the text names. Returns what was skipped and why. An error means that the text
    /// isn't JSON at all, and then nothing is changed.
    pub fn read(&mut self, text: &str) -> Result<Vec<String>, String> {
        let Json::Object(top) = parse(text)? else { return Err("it should start with {".into()) };
        let mut bad = Vec::new();
        for (g, v) in &top {
            if g != "only" { self.group(None, g, v, "", &mut bad); continue }
            let Json::Object(wins) = v else { bad.push("only: should be { }".into()); continue };
            for (name, v) in wins {
                let Some((w, ..)) = WINS.iter().find(|w| w.1 == name) else { bad.push(format!("only.{name}: no such window")); continue };
                let Json::Object(groups) = v else { bad.push(format!("only.{name}: should be {{ }}")); continue };
                for (g, v) in groups { self.group(Some(*w), g, v, &format!("only.{name}."), &mut bad) }
            }
        }
        Ok(bad)
    }

    fn group(&mut self, w: Option<Win>, g: &str, v: &Json, at: &str, bad: &mut Vec<String>) {
        if !GROUPS.iter().any(|x| x.0 == g) { return bad.push(format!("{at}{g}: no such group")) }
        let Json::Object(all) = v else { return bad.push(format!("{at}{g}: should be {{ }}")) };
        for (key, v) in all {
            let mut say = |why: &str| bad.push(format!("{at}{g}.{key}: {why}"));
            if g == "text" && key == "font" {
                match v { Json::Text(s) if w.is_none() && !s.trim().is_empty() => self.set_font(s), _ => say("should be a font's name") }
                continue;
            }
            // "padding" stands for all four paddings, and "margin" for all margins.
            let exact: Vec<K> = KEYS.iter().copied().filter(|k| k.def().group == g && k.def().key == key).collect();
            let found = if exact.is_empty() { KEYS.iter().copied().filter(|k| k.def().group == g && k.def().key.strip_prefix(key.as_str()).is_some_and(|r| r.starts_with('_'))).collect() } else { exact };
            if found.is_empty() { say("no such value"); continue }
            for k in found {
                let d = k.def();
                if w.is_some() && !k.per_window() { say("can't differ between windows"); break }
                let value = match (d.kind, v) {
                    (Kind::Colour, Json::Text(s)) => unhex(s).map(|c| c as i32),
                    (Kind::Switch, Json::Bool(b)) => Some(*b as i32),
                    (Kind::Px | Kind::Number, Json::Number(n)) => {
                        if !(d.least as f64..=d.most as f64).contains(n) { say(&format!("{n} is outside {} to {}", d.least, d.most)); break }
                        Some(n.round() as i32)
                    }
                    _ => None,
                };
                match value {
                    Some(v) => self.set(w, k, v),
                    None => { say(match d.kind { Kind::Colour => "should be a colour such as \"#2F6DA3\"", Kind::Switch => "should be true or false", _ => "should be a number" }); break }
                }
            }
        }
    }
}

/// `#RRGGBB`, with two more digits for how solid it is when it isn't completely.
pub fn hex(c: u32) -> String {
    let solid = 255 - (c >> 24);
    if solid == 255 { format!("#{:06X}", c & 0xFFFFFF) } else { format!("#{:06X}{solid:02X}", c & 0xFFFFFF) }
}

pub fn unhex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None }
    let s: String = if s.len() == 3 || s.len() == 4 { s.chars().flat_map(|c| [c, c]).collect() } else { s.into() };
    let n = u32::from_str_radix(&s, 16).ok()?;
    match s.len() { 6 => Some(n), 8 => Some(n >> 8 | (255 - (n & 255)) << 24), _ => None }
}

/// Hue 0 to 360, saturation and brightness 0 to 100. The see-through part is left out.
pub fn hsv(c: u32) -> (i32, i32, i32) {
    let [r, g, b] = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as f32 / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let d = high - low;
    let h = if d == 0.0 { 0.0 } else if high == r { ((g - b) / d).rem_euclid(6.0) } else if high == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    ((h * 60.0).round() as i32 % 360, if high == 0.0 { 0 } else { (d / high * 100.0).round() as i32 }, (high * 100.0).round() as i32)
}

pub fn from_hsv(h: i32, s: i32, v: i32) -> u32 {
    let (s, v) = (s as f32 / 100.0, v as f32 / 100.0);
    let f = |n: f32| { let k = (n + h as f32 / 60.0) % 6.0; ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32 };
    f(5.0) << 16 | f(3.0) << 8 | f(1.0)
}

enum Json { Object(Vec<(String, Json)>), Array, Text(String), Number(f64), Bool(bool), Null }

fn parse(text: &str) -> Result<Json, String> {
    let mut p = Parser { s: text.trim_start_matches('\u{feff}').as_bytes(), at: 0 };
    let v = p.value(0)?;
    p.space();
    if p.at < p.s.len() { return Err(p.wrong("something is left over")) }
    Ok(v)
}

struct Parser<'a> { s: &'a [u8], at: usize }

impl Parser<'_> {
    fn wrong(&self, what: &str) -> String { format!("line {}: {what}", 1 + self.s[..self.at.min(self.s.len())].iter().filter(|b| **b == b'\n').count()) }
    fn space(&mut self) { while self.s.get(self.at).is_some_and(|b| b.is_ascii_whitespace()) { self.at += 1 } }
    fn take(&mut self, b: u8) -> bool { self.space(); let yes = self.s.get(self.at) == Some(&b); self.at += yes as usize; yes }
    fn word(&mut self, w: &str, v: Json) -> Result<Json, String> {
        if self.s[self.at..].starts_with(w.as_bytes()) { self.at += w.len(); Ok(v) } else { Err(self.wrong("a value can't be read")) }
    }
    fn value(&mut self, deep: usize) -> Result<Json, String> {
        self.space();
        if deep > 16 { return Err(self.wrong("too many levels")) }
        match self.s.get(self.at) {
            Some(b'{') => {
                self.at += 1;
                let mut v = Vec::new();
                loop {
                    if self.take(b'}') { return Ok(Json::Object(v)) }
                    if self.s.get(self.at) != Some(&b'"') { return Err(self.wrong("a name in quotes or } is missing")) }
                    let k = self.string()?;
                    if !self.take(b':') { return Err(self.wrong("a : is missing")) }
                    v.push((k, self.value(deep + 1)?));
                    // A comma after the last value is forgiven.
                    if !self.take(b',') { return if self.take(b'}') { Ok(Json::Object(v)) } else { Err(self.wrong("a , or } is missing")) } }
                }
            }
            Some(b'[') => {
                self.at += 1;
                loop {
                    if self.take(b']') { return Ok(Json::Array) }
                    self.value(deep + 1)?;
                    if !self.take(b',') { return if self.take(b']') { Ok(Json::Array) } else { Err(self.wrong("a , or ] is missing")) } }
                }
            }
            Some(b'"') => Ok(Json::Text(self.string()?)),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            _ => {
                let from = self.at;
                while self.s.get(self.at).is_some_and(|b| b.is_ascii_digit() || b"+-.eE".contains(b)) { self.at += 1 }
                let n = std::str::from_utf8(&self.s[from..self.at]).ok().and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite());
                n.map(Json::Number).ok_or_else(|| self.wrong("a value can't be read"))
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.at += 1;
        let mut out = Vec::new();
        loop {
            match self.s.get(self.at).copied() {
                None | Some(b'\n') => return Err(self.wrong("a closing \" is missing")),
                Some(b'"') => { self.at += 1; return Ok(String::from_utf8_lossy(&out).into_owned()) }
                Some(b'\\') => {
                    self.at += 1;
                    match self.s.get(self.at) {
                        Some(b'u') => {
                            let n = self.s.get(self.at + 1..self.at + 5).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
                            let c = n.and_then(char::from_u32).unwrap_or('\u{fffd}');
                            out.extend(c.to_string().bytes());
                            self.at += 4;
                        }
                        Some(b'n') => out.push(b'\n'),
                        Some(b't') => out.push(b'\t'),
                        Some(b) => out.push(*b),
                        None => {}
                    }
                    self.at += 1;
                }
                Some(b) => { out.push(b); self.at += 1 }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_list_is_sound() {
        for (n, k) in KEYS.iter().enumerate() {
            let d = k.def();
            assert_eq!(*k as usize, n);
            assert_eq!(KEYS.iter().filter(|o| o.def().group == d.group && o.def().key == d.key).count(), 1, "{}.{}", d.group, d.key);
            if d.kind == Kind::Colour { continue }
            for v in [d.tiny, d.normal, d.roomy] { assert!((d.least..=d.most).contains(&v), "{}.{} {v}", d.group, d.key) }
            assert!(d.tiny <= d.normal && d.normal <= d.roomy, "{}.{}", d.group, d.key);
        }
    }
    #[test]
    fn everything_survives_the_file() {
        let mut l = Looks::default();
        for (n, k) in KEYS.iter().enumerate() { l.set(None, *k, if k.def().kind == Kind::Colour { (n as i32) * 0x01020305 } else { k.def().most - n as i32 % 2 * (k.def().most - k.def().least) }) }
        l.set_font("A \"b\" \\ c");
        l.set(Some(Win::Shelf), K::PopLeft, 3); l.set(Some(Win::Pages), K::CPopup, 0x80112233u32 as i32); l.set(Some(Win::Shelf), K::BarHeight, 3);
        let mut b = Looks::default();
        assert_eq!(b.read(&l.json()), Ok(vec![]));
        assert_eq!(b.all, l.all);
        assert_eq!((b.look(Win::Shelf), b.look(Win::Pages), b.only.len()), (l.look(Win::Shelf), l.look(Win::Pages), 2));
    }
    #[test]
    fn part_of_a_file_changes_only_that() {
        let mut l = Looks::default();
        assert_eq!(l.read("{ \"popup\": { \"padding\": 6, }, \"colours\": { \"bar\": \"#12345680\" }, \"only\": { \"shelf\": { \"popup\": { \"padding_top\": 1 } } } }"), Ok(vec![]));
        let s = l.look(Win::Shelf);
        assert_eq!([K::PopLeft, K::PopTop, K::PopRight, K::PopBottom].map(|k| (l.all().get(k), s.get(k))), [(6, 6), (6, 1), (6, 6), (6, 6)]);
        assert_eq!(l.all().colour(K::CBar), 0x7F123456);
        assert_eq!(l.all().get(K::BarHeight), 25);
    }
    #[test]
    fn wrong_values_are_named_and_skipped() {
        let mut l = Looks::default();
        let bad = l.read("{\"bar\":{\"height\":900,\"padding\":\"x\",\"gap\":3,\"huge\":1},\"what\":{},\"colours\":{\"text\":\"red\"},\"only\":{\"shelf\":{\"bar\":{\"height\":20}},\"x\":{}},\"edges\":[1]}").unwrap();
        assert_eq!(bad, ["bar.height: 900 is outside 16 to 80", "bar.padding: should be a number", "bar.huge: no such value", "what: no such group", "colours.text: should be a colour such as \"#2F6DA3\"", "only.shelf.bar.height: can't differ between windows", "only.x: no such window", "edges: should be { }"]);
        assert_eq!(l.all().get(K::BarGap), 3);
        assert_eq!(l.all().get(K::BarHeight), 25);
        let before = l.clone();
        assert_eq!(l.read("{\n \"bar\": {\n  \"height\" 20 } }"), Err("line 3: a : is missing".into()));
        for s in ["", "{", "[", "{\"a\":", "\"\\", "{\"a\":\"", "nul", "{} x", "1e999", "\"\\u12"] { assert!(l.read(s).is_err(), "{s}") }
        assert!(l.read(&"[".repeat(100_000)).is_err());
        assert_eq!(l, before);
    }
    #[test]
    fn sizes_and_colours_move_apart() {
        let mut l = Looks::default();
        l.set(None, K::CText, 5); l.set(Some(Win::Shelf), K::PopLeft, 99);
        l.preset(Preset::Tiny);
        assert_eq!((l.all().get(K::BarHeight), l.all().get(K::CText), l.look(Win::Shelf).get(K::PopLeft), l.size_now()), (18, 5, 6, 0));
        for n in 0..=100 { l.size(n); assert!((l.size_now() - n).abs() <= 2, "{n} {}", l.size_now()) }
        l.preset(Preset::Normal); l.preset(Preset::Dark);
        assert_eq!(l, Looks::default());
        l.preset(Preset::Clear); assert_eq!(l.clear_now(), 45);
        l.clear(0); assert_eq!(l, Looks::default());
        l.preset(Preset::Light); assert_eq!(l.all().colour(K::CPopup), 0xFFFFFF);
    }
    #[test]
    fn colours() {
        for c in [0u32, 0xFFFFFF, 0x2F6DA3, 0x80FF0010, 0xFF000000] { assert_eq!(unhex(&hex(c)), Some(c)) }
        assert_eq!((unhex("#abc"), unhex("12"), unhex("#GGGGGG")), (Some(0xAABBCC), None, None));
        for c in [0xFF0000u32, 0x00FF00, 0x0000FF, 0x2F6DA3, 0xFFFFFF, 0, 0x808080, 0xF2A65A] {
            let (h, s, v) = hsv(c);
            let d = from_hsv(h, s, v);
            for i in [16, 8, 0] { assert!(((c >> i & 255) as i32 - (d >> i & 255) as i32).abs() <= 4, "{c:06X} {d:06X}") }
        }
    }
}
