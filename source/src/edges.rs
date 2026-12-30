//! The pixel ruler's sums: where a colour ends, what a drag spans, and the saved choices. No Windows calls.

/// A box of pixels. Every side is the last pixel that belongs to it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

impl Span {
    pub fn wide(self) -> i32 { self.right - self.left + 1 }
    pub fn high(self) -> i32 { self.bottom - self.top + 1 }
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Span {
        Span { left: a.0.min(b.0), top: a.1.min(b.1), right: a.0.max(b.0), bottom: a.1.max(b.1) }
    }
}

/// How far one colour goes from a point, straight left, up, right and down, inside `all`. Every pixel is compared
/// with the one at the point, as PowerToys does: red, green and blue may differ by `edge` together.
pub fn reach(pixel: impl Fn(i32, i32) -> u32, all: Span, at: (i32, i32), edge: i32) -> Span {
    let start = pixel(at.0, at.1);
    let same = |x: i32, y: i32| {
        let c = pixel(x, y);
        [0, 8, 16].iter().map(|s| ((c >> s & 255) as i32 - (start >> s & 255) as i32).abs()).sum::<i32>() <= edge
    };
    let go = |dx: i32, dy: i32| {
        let (mut x, mut y) = at;
        while (all.left..=all.right).contains(&(x + dx)) && (all.top..=all.bottom).contains(&(y + dy)) && same(x + dx, y + dy) { (x, y) = (x + dx, y + dy) }
        (x, y)
    };
    Span { left: go(-1, 0).0, top: go(0, -1).1, right: go(1, 0).0, bottom: go(0, 1).1 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape { Cross, Across, Down, Box }

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Cross, Shape::Across, Shape::Down, Shape::Box];
    /// Also the name in the settings file. Never change one that has shipped.
    pub fn name(self) -> &'static str { match self { Shape::Cross => "Cross", Shape::Across => "Across", Shape::Down => "Down", Shape::Box => "Box" } }
    /// The width and height it shows.
    pub fn sizes(self, s: Span) -> [Option<i32>; 2] { [(self != Shape::Down).then(|| s.wide()), (self != Shape::Across).then(|| s.high())] }
}

/// What the pixel ruler remembers for next time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Choices { pub shape: Shape, /** How different a colour must be to count as an edge. */ pub edge: i32, pub mm: bool }

impl Default for Choices {
    fn default() -> Self { Choices { shape: Shape::Cross, edge: 30, mm: true } }
}

impl Choices {
    /// One notch of the mouse wheel is one step.
    pub fn step(&mut self, by: i32) { self.edge = (self.edge + by * 15).clamp(0, 255) }
    pub fn text(&self) -> String { format!("shape={}\nedge={}\nmm={}\n", self.shape.name(), self.edge, self.mm as u8) }
    pub fn parse(text: &str) -> Choices {
        let mut c = Choices::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "shape" => if let Some(s) = Shape::ALL.into_iter().find(|s| s.name() == v) { c.shape = s },
                "edge" => if let Ok(n @ 0..=255) = v.parse() { c.edge = n },
                "mm" => c.mm = v == "1",
                _ => {}
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A white picture, 20 by 10, with a grey box covering x 5 to 14 and y 2 to 6.
    fn picture(x: i32, y: i32) -> u32 { if (5..=14).contains(&x) && (2..=6).contains(&y) { 0x808080 } else { 0xFFFFFF } }
    const ALL: Span = Span { left: 0, top: 0, right: 19, bottom: 9 };

    #[test]
    fn cross_reaches_the_last_pixel_of_the_same_colour_each_way() {
        let s = reach(picture, ALL, (7, 3), 30);
        assert_eq!(s, Span { left: 5, top: 2, right: 14, bottom: 6 });
        assert_eq!((s.wide(), s.high()), (10, 5));
    }
    #[test]
    fn cross_stops_at_the_screen_edge() {
        assert_eq!(reach(picture, ALL, (0, 0), 30), ALL);
        assert_eq!(reach(picture, Span { left: 2, top: 0, right: 17, bottom: 9 }, (6, 9), 30), Span { left: 2, top: 7, right: 17, bottom: 9 });
    }
    #[test]
    fn difference_counts_all_three_channels_together() {
        let fade = |x: i32, _: i32| if x < 3 { 0x101010 } else { 0x1A1A1A };
        let at = |d| reach(fade, Span { left: 0, top: 0, right: 9, bottom: 0 }, (0, 0), d).right;
        assert_eq!((at(29), at(30)), (2, 9));
    }
    #[test]
    fn very_different_colours_always_count() {
        let two = |x: i32, _: i32| if x < 3 { 0x000000 } else { 0x555556 };
        assert_eq!(reach(two, Span { left: 0, top: 0, right: 9, bottom: 0 }, (0, 0), 30).right, 2);
    }
    #[test]
    fn a_drag_counts_both_ends_in_any_direction() {
        let s = Span::between((10, 8), (4, 3));
        assert_eq!((s, s.wide(), s.high()), (Span { left: 4, top: 3, right: 10, bottom: 8 }, 7, 6));
    }
    #[test]
    fn choices_survive_saving_and_damage() {
        let c = Choices { shape: Shape::Down, edge: 45, mm: false };
        assert_eq!(Choices::parse(&c.text()), c);
        assert_eq!(Choices::parse("shape=what\nedge=900\n\u{0}"), Choices { shape: Shape::Cross, edge: 30, mm: true });
    }
    #[test]
    fn wheel_steps_stay_in_range() {
        let mut c = Choices::default();
        c.step(-3); assert_eq!(c.edge, 0);
        c.step(1); assert_eq!(c.edge, 15);
        c.step(99); assert_eq!(c.edge, 255);
    }
    #[test]
    fn numbers_follow_the_shape() {
        let s = Span { left: 0, top: 0, right: 99, bottom: 49 };
        assert_eq!(Shape::Cross.sizes(s), [Some(100), Some(50)]);
        assert_eq!(Shape::Across.sizes(s), [Some(100), None]);
        assert_eq!(Shape::Down.sizes(s), [None, Some(50)]);
        assert_eq!(Shape::Box.sizes(s), [Some(100), Some(50)]);
    }
}
