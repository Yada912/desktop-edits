//! The ruler's sums: units, tick marks, resizing, and each screen's true scale. No Windows calls.

/// A bank card's size in millimetres, the same everywhere (ISO/IEC 7810 ID-1).
pub const CARD: (f64, f64) = (85.60, 53.98);
/// Smallest side of the ruler, in pixels.
const LEAST: i32 = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit { Mm, Cm, Inch }

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Mm, Unit::Cm, Unit::Inch];
    pub fn name(self) -> &'static str { match self { Unit::Mm => "mm", Unit::Cm => "cm", Unit::Inch => "in" } }
    pub fn say(self, mm: f64) -> String {
        match self { Unit::Mm => format!("{mm:.1} mm"), Unit::Cm => format!("{:.2} cm", mm / 10.0), Unit::Inch => format!("{:.2} in", mm / 25.4) }
    }
    /// The gap between marks in millimetres, how many make a middle mark, and how many a numbered one.
    pub fn marks(self) -> (f64, usize, usize) {
        match self { Unit::Inch => (25.4 / 8.0, 4, 8), _ => (1.0, 5, 10) }
    }
    /// The number at the n-th numbered mark.
    pub fn number(self, n: usize) -> usize { if self == Unit::Mm { n * 10 } else { n } }
}

/// The diagonal's length, and its angle up from the bottom edge in degrees.
pub fn diagonal(w: f64, h: f64) -> (f64, f64) { (w.hypot(h), h.atan2(w).to_degrees()) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

pub const LEFT: u8 = 1;
pub const TOP: u8 = 2;
pub const RIGHT: u8 = 4;
pub const BOTTOM: u8 = 8;

impl Area {
    /// Moves the held edges by the given distance; with none held, moves the whole area. The other edges stay put.
    pub fn dragged(self, held: u8, dx: i32, dy: i32) -> Area {
        let mut a = self;
        if held == 0 { (a.x, a.y) = (a.x + dx, a.y + dy) }
        if held & RIGHT != 0 { a.w = (self.w + dx).max(LEAST) }
        if held & BOTTOM != 0 { a.h = (self.h + dy).max(LEAST) }
        if held & LEFT != 0 { a.w = (self.w - dx).max(LEAST); a.x = self.x + self.w - a.w }
        if held & TOP != 0 { a.h = (self.h - dy).max(LEAST); a.y = self.y + self.h - a.h }
        a
    }
    /// The same drag, keeping a bank card's shape. A corner follows whichever direction moved more.
    pub fn card(self, held: u8, dx: i32, dy: i32) -> Area {
        if held == 0 { return self.dragged(0, dx, dy) }
        let shape = CARD.0 / CARD.1;
        let free = self.dragged(held, dx, dy);
        let (by_w, by_h) = (free.w as f64, free.h as f64 * shape);
        let across = if held & (LEFT | RIGHT) == 0 { by_h } else if held & (TOP | BOTTOM) == 0 { by_w } else if (by_w - self.w as f64).abs() >= (by_h - self.w as f64).abs() { by_w } else { by_h };
        let w = (across.round() as i32).max(40);
        let h = (w as f64 / shape).round() as i32;
        Area { x: if held & LEFT != 0 { self.x + self.w - w } else { self.x }, y: if held & TOP != 0 { self.y + self.h - h } else { self.y }, w, h }
    }
}

/// One screen's true scale: its longer and shorter side in pixels when measured, and pixels per millimetre then.
/// Longer and shorter, not width and height, because the laptop can be turned on its side.
#[derive(Clone, PartialEq, Debug)]
struct Screen { id: String, sides: (i32, i32), scale: f64 }

fn sides((w, h): (i32, i32)) -> (i32, i32) { (w.max(h), w.min(h)) }

#[derive(Clone, PartialEq, Debug)]
pub struct Saved { pub unit: Unit, /** The ruler's last size, in millimetres. */ pub size: (f64, f64), screens: Vec<Screen> }

impl Default for Saved {
    fn default() -> Self { Saved { unit: Unit::Mm, size: (100.0, 60.0), screens: Vec::new() } }
}

pub fn sensible(scale: f64) -> bool { (1.5..=40.0).contains(&scale) }

/// The width and height of a screen's glass in millimetres, from the description its maker stored in it (EDID).
/// None when it is damaged, or holds only the screen's shape, as projectors and some televisions do.
pub fn makers_size(e: &[u8]) -> Option<(f64, f64)> {
    if e.len() < 128 || e[..8] != [0, 255, 255, 255, 255, 255, 255, 0] { return None }
    // In millimetres with the screen's own resolution, if that is given. Otherwise in whole centimetres.
    let fine = (e[54] != 0 || e[55] != 0).then(|| (e[66] as u32 | (e[68] as u32 >> 4) << 8, e[67] as u32 | (e[68] as u32 & 15) << 8));
    let coarse = (e[21] as u32 * 10, e[22] as u32 * 10);
    let real = |(w, h): (u32, u32)| w >= 50 && h >= 50 && ![(160, 90), (160, 100), (1600, 900), (1600, 1000)].contains(&(w, h));
    fine.filter(|s| real(*s)).or(Some(coarse).filter(|s| real(*s))).map(|(w, h)| (w as f64, h as f64))
}

/// Pixels per millimetre for a glass of this size, whichever way it is turned.
pub fn auto_scale(mm: (f64, f64), px: (i32, i32)) -> f64 {
    let px = sides(px);
    let (long, short) = (px.0 as f64 / mm.0.max(mm.1), px.1 as f64 / mm.0.min(mm.1));
    // A picture of another shape has black edges on two sides, and fills the glass the other way.
    if (long / short - 1.0).abs() < 0.03 { long } else { long.max(short) }
}

impl Saved {
    /// Pixels per millimetre for a screen that has been measured, also after it was turned or its resolution changed.
    /// None if its shape changed: the picture may then be stretched or have black edges, so only a new match can tell.
    pub fn scale(&self, id: &str, size: (i32, i32)) -> Option<f64> {
        let s = self.screens.iter().find(|s| s.id == id)?;
        let now = sides(size);
        let (long, short) = (now.0 as f64 / s.sides.0 as f64, now.1 as f64 / s.sides.1 as f64);
        ((long / short - 1.0).abs() < 0.01).then_some(s.scale * long)
    }
    pub fn learn(&mut self, id: &str, size: (i32, i32), scale: f64) {
        self.screens.retain(|s| s.id != id);
        self.screens.push(Screen { id: id.into(), sides: sides(size), scale });
    }
    pub fn forget(&mut self, id: &str) { self.screens.retain(|s| s.id != id); }
    pub fn text(&self) -> String {
        let mut t = format!("unit={}\nsize={:.1} {:.1}\n", self.unit.name(), self.size.0, self.size.1);
        for s in &self.screens { t += &format!("screen={}x{} {:.5} {}\n", s.sides.0, s.sides.1, s.scale, s.id) }
        t
    }
    pub fn parse(text: &str) -> Saved {
        let mut v = Saved::default();
        for (k, line) in text.lines().filter_map(|l| l.split_once('=')) {
            let mut f = line.splitn(3, ' ');
            match k {
                "unit" => if let Some(u) = Unit::ALL.into_iter().find(|u| u.name() == line) { v.unit = u },
                "size" => if let (Some(Ok(w)), Some(Ok(h))) = (f.next().map(str::parse::<f64>), f.next().map(str::parse::<f64>)) {
                    if (1.0..5000.0).contains(&w) && (1.0..5000.0).contains(&h) { v.size = (w, h) }
                },
                "screen" => if let (Some((Ok(w), Ok(h))), Some(Ok(scale)), Some(id)) = (f.next().and_then(|v| v.split_once('x')).map(|(w, h)| (w.parse::<i32>(), h.parse::<i32>())), f.next().map(str::parse::<f64>), f.next()) {
                    if w > 0 && h > 0 && sensible(scale) { v.learn(id, (w, h), scale) }
                },
                _ => {}
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A screen's stored description, as far as sizes go: 1920 by 1200 pixels on 301 by 188 mm.
    fn stored(mm: (u32, u32)) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        (e[21], e[22]) = (30, 19);
        (e[54], e[55]) = (1, 58);
        (e[66], e[67], e[68]) = (mm.0 as u8, mm.1 as u8, ((mm.0 >> 8) << 4 | mm.1 >> 8) as u8);
        e
    }
    #[test]
    fn reads_the_makers_size() {
        assert_eq!(makers_size(&stored((301, 188))), Some((301.0, 188.0)));
    }
    #[test]
    fn falls_back_to_whole_centimetres() {
        assert_eq!(makers_size(&stored((0, 0))), Some((300.0, 190.0)));
    }
    #[test]
    fn refuses_sizes_that_are_only_a_shape_or_damaged() {
        let mut only_shape = stored((160, 90));
        (only_shape[21], only_shape[22]) = (16, 9);
        assert_eq!(makers_size(&only_shape), None);
        assert_eq!(makers_size(&stored((301, 188))[..60]), None);
        assert_eq!(makers_size(&[7; 128]), None);
    }
    #[test]
    fn auto_scale_follows_turning_and_black_edges() {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(auto_scale((300.0, 200.0), (1920, 1280)), 6.4));
        assert!(near(auto_scale((300.0, 200.0), (1280, 1920)), 6.4));
        // A 4:3 picture in the middle of a wide screen fills its height, not its width.
        assert!(near(auto_scale((320.0, 180.0), (1440, 1080)), 6.0));
    }
    #[test]
    fn going_back_to_auto_forgets_only_that_screen() {
        let mut s = Saved::default();
        s.learn("a", (1920, 1080), 5.0);
        s.learn("b", (1920, 1080), 6.0);
        s.forget("a");
        assert_eq!((s.scale("a", (1920, 1080)), s.scale("b", (1920, 1080))), (None, Some(6.0)));
    }
    #[test]
    fn sums() {
        let (d, a) = diagonal(30.0, 40.0);
        assert!((d - 50.0).abs() < 1e-9 && (a - 53.1301).abs() < 1e-3);
        assert_eq!((Unit::Mm.say(210.0), Unit::Cm.say(210.0), Unit::Inch.say(210.0)), ("210.0 mm".into(), "21.00 cm".into(), "8.27 in".into()));
    }
    #[test]
    fn dragging_keeps_the_other_edges() {
        let a = Area { x: 10, y: 20, w: 100, h: 50 };
        assert_eq!(a.dragged(0, 5, -5), Area { x: 15, y: 15, ..a });
        assert_eq!(a.dragged(LEFT | TOP, 10, 10), Area { x: 20, y: 30, w: 90, h: 40 });
        assert_eq!(a.dragged(RIGHT, 7, 99), Area { w: 107, ..a });
        let b = a.dragged(LEFT | TOP, 500, 500);
        assert_eq!((b.x + b.w, b.y + b.h, b.w, b.h), (110, 70, LEAST, LEAST));
    }
    #[test]
    fn card_keeps_its_shape() {
        let a = Area { x: 100, y: 100, w: 428, h: 270 };
        for (held, dx, dy) in [(RIGHT, 72, 0), (BOTTOM, 0, 40), (LEFT | TOP, -60, 3), (RIGHT | BOTTOM, 2, -50)] {
            let b = a.card(held, dx, dy);
            assert!((b.w as f64 / CARD.0 - b.h as f64 / CARD.1).abs() < 0.02, "{b:?}");
            assert!(b.w != a.w);
            if held & LEFT != 0 { assert_eq!((b.x + b.w, b.y + b.h), (528, 370)) } else { assert_eq!((b.x, b.y), (100, 100)) }
        }
    }
    #[test]
    fn saved_scale() {
        let mut s = Saved { unit: Unit::Inch, ..Default::default() };
        s.learn("MONITOR\\ABC 1", (1920, 1200), 6.4);
        s.learn("MONITOR\\ABC 1", (1920, 1200), 6.35);
        s.learn("other", (2560, 1440), 4.3);
        assert_eq!(Saved::parse(&s.text()), s);
        assert_eq!(s.scale("MONITOR\\ABC 1", (960, 600)), Some(3.175));
        assert_eq!(s.scale("new", (960, 600)), None);
        // Turned on its side (1920 x 1200 became 1200 x 1920): the pixels are the same size.
        assert_eq!(s.scale("MONITOR\\ABC 1", (1200, 1920)), Some(6.35));
        // A different shape may be stretched, so it has to be matched again.
        assert_eq!(s.scale("MONITOR\\ABC 1", (1920, 1080)), None);
        assert_eq!(Saved::parse("unit=ell\nsize=-4 x\nscreen=0x9 5 a\nscreen=100x50 900 b\nscreen=1920 6 c\nscreen=9"), Saved::default());
    }
}
