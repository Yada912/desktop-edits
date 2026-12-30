//! What the settings window manages: which items the bar shows, where, and how much of each.
//! Plain data with no Windows calls, saved as a small text file.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id { Mic, Awake, Text, Colour, Ruler, Pixels, Shelf, Temps, Cpu, Ram, Up, Down, Net, Gpu, Ssd, Battery, Charge, Clock }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side { Left, Middle, Right }

pub struct Kind {
    pub id: Id,
    /// Name in the settings file. Never change one that has shipped.
    pub key: &'static str,
    pub name: &'static str,
    side: Side,
    /// What can be shown; the number of each part is its bit in `Slot::parts`.
    pub parts: &'static [&'static str],
    default: u8,
    /// Things to count: name, least, most, default.
    pub steps: &'static [(&'static str, u8, u8, u8)],
}

pub const ICON: u8 = 1;
pub const KINDS: [Kind; 18] = [
    Kind { id: Id::Mic, key: "mic", name: "Microphone", side: Side::Left, parts: &["Word when muted"], default: 1, steps: &[] },
    Kind { id: Id::Awake, key: "awake", name: "Keep awake", side: Side::Left, parts: &["Word when on"], default: 1, steps: &[] },
    Kind { id: Id::Text, key: "text", name: "Text grabber", side: Side::Left, parts: &[], default: 0, steps: &[("Recent", 0, 6, 3), ("Words", 1, 4, 2)] },
    Kind { id: Id::Colour, key: "colour", name: "Colour picker", side: Side::Left, parts: &[], default: 0, steps: &[("Recent", 0, 6, 3)] },
    Kind { id: Id::Ruler, key: "ruler", name: "Screen ruler", side: Side::Left, parts: &[], default: 0, steps: &[] },
    Kind { id: Id::Pixels, key: "pixels", name: "Pixel ruler", side: Side::Left, parts: &[], default: 0, steps: &[] },
    Kind { id: Id::Shelf, key: "shelf", name: "Shelf", side: Side::Middle, parts: &["Item count", "Memory and CPU use"], default: 3, steps: &[] },
    Kind { id: Id::Temps, key: "temps", name: "Temperatures", side: Side::Right, parts: &["Highest reading"], default: 0, steps: &[] },
    Kind { id: Id::Cpu, key: "cpu", name: "CPU", side: Side::Right, parts: &["Icon", "Use", "Temperature"], default: 7, steps: &[] },
    Kind { id: Id::Ram, key: "ram", name: "RAM", side: Side::Right, parts: &["Icon", "Use", "GB used"], default: 3, steps: &[] },
    Kind { id: Id::Up, key: "send", name: "Send", side: Side::Right, parts: &["Icon", "Rate"], default: 3, steps: &[] },
    Kind { id: Id::Down, key: "receive", name: "Receive", side: Side::Right, parts: &["Icon", "Rate"], default: 3, steps: &[] },
    Kind { id: Id::Net, key: "speed", name: "Connection speed", side: Side::Right, parts: &["Icon", "Download", "Upload"], default: 7, steps: &[] },
    Kind { id: Id::Gpu, key: "graphics", name: "Graphics", side: Side::Right, parts: &["Icon", "Use", "Temperature"], default: 7, steps: &[] },
    Kind { id: Id::Ssd, key: "ssd", name: "SSD", side: Side::Right, parts: &["Icon", "Use", "Temperature"], default: 7, steps: &[] },
    Kind { id: Id::Battery, key: "battery", name: "Battery", side: Side::Right, parts: &["Icon", "Percentage"], default: 3, steps: &[] },
    Kind { id: Id::Charge, key: "charge", name: "Charge limit", side: Side::Right, parts: &[], default: 0, steps: &[] },
    Kind { id: Id::Clock, key: "clock", name: "Clock", side: Side::Right, parts: &["Time", "Date"], default: 1, steps: &[] },
];

pub fn kind(id: Id) -> &'static Kind {
    KINDS.iter().find(|k| k.id == id).expect("every Id has a Kind")
}

#[derive(Clone, PartialEq, Debug)]
pub struct Slot { pub id: Id, pub side: Side, pub on: bool, pub parts: u8, pub steps: [u8; 2] }

impl Slot {
    fn new(k: &Kind) -> Slot {
        let n = |i: usize| k.steps.get(i).map_or(0, |s| s.3);
        Slot { id: k.id, side: k.side, on: true, parts: k.default, steps: [n(0), n(1)] }
    }
    pub fn has(&self, bit: u8) -> bool { self.parts & bit != 0 }
    pub fn step(&mut self, i: usize, by: i8) {
        if let Some((_, least, most, _)) = kind(self.id).steps.get(i) {
            self.steps[i] = self.steps[i].saturating_add_signed(by).clamp(*least, *most);
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub every: u32,
    pub fahrenheit: bool,
    pub pause: bool,
    pub animate: bool,
    /// Temperature in °C from which an icon turns orange; 0 is never.
    pub warn: i32,
    /// The charge limit last chosen here, 80 or 100; 0 until the button is first used.
    pub charge: u8,
    pub list: Vec<Slot>,
}

impl Default for Config {
    fn default() -> Self {
        let list = KINDS.iter().map(Slot::new).collect();
        Config { every: 2, fahrenheit: false, pause: true, animate: true, warn: 85, charge: 0, list }
    }
}

impl Config {
    pub fn slot(&mut self, id: Id) -> &mut Slot {
        self.list.iter_mut().find(|s| s.id == id).expect("the list always holds every item")
    }

    /// Anything missing or unreadable keeps its default, so a damaged file never stops the dock.
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        let mut list: Vec<Slot> = Vec::new();
        for line in text.lines() {
            let Some((key, v)) = line.split_once('=') else { continue };
            match key {
                "every" => if let Ok(n @ (1 | 2 | 5 | 10)) = v.parse() { c.every = n },
                "fahrenheit" => c.fahrenheit = v == "1",
                "pause" => c.pause = v == "1",
                "animate" => c.animate = v == "1",
                "warn" => if let Ok(n @ (0 | 70 | 85 | 95)) = v.parse() { c.warn = n },
                "charge" => if let Ok(n @ (80 | 100)) = v.parse() { c.charge = n },
                "item" => {
                    let f: Vec<&str> = v.split(' ').collect();
                    let [key, side, on, parts, ref counts @ ..] = f[..] else { continue };
                    let Some(k) = KINDS.iter().find(|k| k.key == key) else { continue };
                    if list.iter().any(|s| s.id == k.id) { continue }
                    let side = match side { _ if k.side == Side::Middle => Side::Middle, "left" => Side::Left, _ => Side::Right };
                    let all = (1u16 << k.parts.len()) as u8 - 1;
                    let mut s = Slot { side, on: on == "1", parts: parts.parse().unwrap_or(k.default) & all, ..Slot::new(k) };
                    for (i, n) in counts.iter().take(k.steps.len()).enumerate() {
                        if let Ok(n) = n.parse() { s.steps[i] = n }
                        s.step(i, 0);
                    }
                    list.push(s);
                }
                _ => {}
            }
        }
        for s in c.list {
            if !list.iter().any(|x| x.id == s.id) { list.push(s) }
        }
        c.list = list;
        c
    }

    pub fn text(&self) -> String {
        let n = |b: bool| b as u8;
        let mut t = format!("every={}\nfahrenheit={}\npause={}\nanimate={}\nwarn={}\ncharge={}\n", self.every, n(self.fahrenheit), n(self.pause), n(self.animate), self.warn, self.charge);
        for s in &self.list {
            let side = match s.side { Side::Left => "left", Side::Middle => "middle", Side::Right => "right" };
            t += &format!("item={} {} {} {} {} {}\n", kind(s.id).key, side, n(s.on), s.parts, s.steps[0], s.steps[1]);
        }
        t
    }

    /// The nearest item on the same side, in the direction `step` (-1 or 1).
    fn neighbour(&self, id: Id, step: isize) -> Option<(usize, usize)> {
        let a = self.list.iter().position(|s| s.id == id)?;
        let mut b = a as isize + step;
        while let Some(s) = usize::try_from(b).ok().and_then(|b| self.list.get(b)) {
            if s.side == self.list[a].side { return Some((a, b as usize)) }
            b += step;
        }
        None
    }
    pub fn can_shift(&self, id: Id, step: isize) -> bool { self.neighbour(id, step).is_some() }
    pub fn shift(&mut self, id: Id, step: isize) {
        if let Some((a, b)) = self.neighbour(id, step) { self.list.swap(a, b) }
    }
    pub fn other_side(&mut self, id: Id) {
        let Some(a) = self.list.iter().position(|s| s.id == id) else { return };
        let mut s = self.list.remove(a);
        s.side = match s.side { Side::Left => Side::Right, Side::Right => Side::Left, m => m };
        self.list.push(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.every = 5; c.fahrenheit = true; c.slot(Id::Mic).on = false; c.slot(Id::Cpu).parts = 2; c.other_side(Id::Clock); c.shift(Id::Ram, -1); c.warn = 0; c.charge = 80; c.slot(Id::Text).step(1, 1); c.slot(Id::Colour).step(0, -9);
        assert_eq!(Config::parse(&c.text()), c);
    }
    #[test]
    fn bad_files_are_survivable() {
        assert_eq!(Config::parse(""), Config::default());
        assert_eq!(Config::parse("every=0\nitem=cpu\nitem=what left 1 1\n\u{0}garbage"), Config::default());
        let mut c = Config::parse("item=clock left 1 255\nitem=clock right 0 0\nitem=shelf left 1 3\nitem=text left 1 0 99 x\ncharge=60");
        assert_eq!(c.list.len(), KINDS.len());
        assert_eq!(c.list[0], Slot { id: Id::Clock, side: Side::Left, on: true, parts: 3, steps: [0, 0] });
        assert_eq!((c.slot(Id::Text).steps, c.charge), ([6, 2], 0));
        assert_eq!(c.list[1].side, Side::Middle);
    }
    #[test]
    fn moving_stays_on_its_side() {
        let mut c = Config::default();
        assert!(!c.can_shift(Id::Mic, -1) && !c.can_shift(Id::Pixels, 1) && !c.can_shift(Id::Shelf, 1));
        c.shift(Id::Awake, -1);
        assert_eq!(c.list[0].id, Id::Awake);
        c.other_side(Id::Mic);
        assert_eq!(c.list.last().map(|s| (s.id, s.side)), Some((Id::Mic, Side::Right)));
        c.shift(Id::Clock, -1);
        assert!(c.can_shift(Id::Mic, -1));
    }
}
