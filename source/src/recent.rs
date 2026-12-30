//! The last few colours and texts picked from the screen, and the ways to copy each. No Windows calls.

/// How many are kept; the dock shows at most this many.
const KEEP: usize = 6;

#[derive(Default)]
pub struct Recent { pub colours: Vec<u32>, pub texts: Vec<String> }

fn put<T: PartialEq>(list: &mut Vec<T>, v: T) {
    list.retain(|x| *x != v);
    list.insert(0, v);
    list.truncate(KEEP);
}

impl Recent {
    /// Only colours are saved. Texts may be private, so they are forgotten when the dock closes.
    pub fn parse(text: &str) -> Recent {
        let colours = text.lines().filter_map(|l| u32::from_str_radix(l.strip_prefix('#')?, 16).ok()).filter(|c| *c <= 0xFFFFFF).take(KEEP).collect();
        Recent { colours, texts: Vec::new() }
    }
    pub fn text(&self) -> String { self.colours.iter().map(|c| format!("{}\n", hex(*c))).collect() }
    pub fn add_colour(&mut self, c: u32) { put(&mut self.colours, c) }
    pub fn add_text(&mut self, t: String) { put(&mut self.texts, t) }
}

pub fn hex(c: u32) -> String { format!("#{c:06X}") }

/// The names and text of every form a colour can be copied in.
pub fn forms(c: u32) -> [(&'static str, String); 4] {
    let [_, r, g, b] = c.to_be_bytes();
    let v = [r, g, b].map(|x| x as f64 / 255.0);
    let (max, min) = (v.iter().cloned().fold(0.0, f64::max), v.iter().cloned().fold(1.0, f64::min));
    let (d, light) = (max - min, (max + min) / 2.0);
    let turn = if d == 0.0 { 0.0 } else if max == v[0] { ((v[1] - v[2]) / d).rem_euclid(6.0) } else if max == v[1] { (v[2] - v[0]) / d + 2.0 } else { (v[0] - v[1]) / d + 4.0 };
    let hue = (turn * 60.0).round() as u32 % 360;
    let per = |x: f64| (x * 100.0).round() as u32;
    let sl = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * light - 1.0).abs()) };
    let sv = if max == 0.0 { 0.0 } else { d / max };
    [
        ("HEX", hex(c)),
        ("RGB", format!("rgb({r}, {g}, {b})")),
        ("HSL", format!("hsl({hue}, {}%, {}%)", per(sl), per(light))),
        ("HSV", format!("hsv({hue}, {}%, {}%)", per(sv), per(max))),
    ]
}

/// The first few words, then dots if there is more.
pub fn short(text: &str, words: usize) -> String {
    let mut all = text.split_whitespace();
    let mut s = all.by_ref().take(words).collect::<Vec<_>>().join(" ");
    let mut more = all.next().is_some();
    if s.chars().count() > 24 {
        s = s.chars().take(22).collect();
        more = true;
    }
    if more { s += "..." }
    s
}

pub fn lines(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colour_forms() {
        let f = |c| forms(c).map(|x| x.1);
        assert_eq!(f(0xF2A65A), ["#F2A65A", "rgb(242, 166, 90)", "hsl(30, 85%, 65%)", "hsv(30, 63%, 95%)"]);
        assert_eq!(f(0x000000), ["#000000", "rgb(0, 0, 0)", "hsl(0, 0%, 0%)", "hsv(0, 0%, 0%)"]);
        assert_eq!(f(0xFFFFFF)[2..], ["hsl(0, 0%, 100%)", "hsv(0, 0%, 100%)"]);
        assert_eq!(f(0xFF0001)[2], "hsl(360, 100%, 50%)".replace("360", "0"));
        assert_eq!(f(0x1F4E5F)[2], "hsl(196, 51%, 25%)");
    }
    #[test]
    fn newest_first_without_repeats() {
        let mut r = Recent::default();
        for c in [1, 2, 3, 1, 4, 5, 6, 7] { r.add_colour(c) }
        assert_eq!(r.colours, [7, 6, 5, 4, 1, 3]);
        assert_eq!(Recent::parse(&r.text()).colours, r.colours);
        assert!(Recent::parse("junk\n#GG\n#1234567\n").colours.is_empty());
    }
    #[test]
    fn previews() {
        assert_eq!(short("Meet at the north gate", 2), "Meet at...");
        assert_eq!(short(" Two\r\nwords ", 2), "Two words");
        assert_eq!(short("https://example.org/a/very/long/address", 2), "https://example.org/a/...");
        assert_eq!(lines("a\r\n\r\n b "), ["a", "b"]);
    }
}
