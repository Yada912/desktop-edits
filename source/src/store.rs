//! The Shelf's items and which are selected. No Windows calls.
//! Files are kept as links to where they are, so removing an item never touches the file.

#[derive(Clone, PartialEq, Debug)]
pub enum Thing { File(String), Text(String) }

#[derive(Clone, PartialEq, Debug)]
pub struct Entry { pub thing: Thing, pub on: bool }

#[derive(Default)]
pub struct Shelf { pub list: Vec<Entry>, anchor: Option<usize> }

impl Thing {
    pub fn name(&self) -> &str {
        match self {
            Thing::File(p) => p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p),
            Thing::Text(t) => t.lines().find(|l| !l.trim().is_empty()).unwrap_or(t).trim(),
        }
    }
    pub fn is_link(&self) -> bool {
        matches!(self, Thing::Text(t) if (t.starts_with("http://") || t.starts_with("https://")) && !t.trim().contains(char::is_whitespace))
    }
    pub fn note(&self) -> String {
        match self {
            Thing::File(p) => match self.name().rsplit_once('.') {
                Some((stem, e)) if !stem.is_empty() && e.len() <= 5 => format!("{} file", e.to_uppercase()),
                _ if p.ends_with('\\') => "Drive".into(),
                _ => "File or folder".into(),
            },
            _ if self.is_link() => "Link".into(),
            _ => "Text".into(),
        }
    }
    pub fn value(&self) -> &str { match self { Thing::File(s) | Thing::Text(s) => s } }
}

impl Shelf {
    pub fn parse(text: &str) -> Shelf {
        let list = text.lines().filter_map(|l| {
            let (k, v) = l.split_once('\t')?;
            let thing = match k { "file" => Thing::File(v.into()), "text" => Thing::Text(unescape(v)), _ => return None };
            Some(Entry { thing, on: false })
        }).collect();
        Shelf { list, anchor: None }
    }
    pub fn text(&self) -> String {
        self.list.iter().map(|e| match &e.thing { Thing::File(p) => format!("file\t{p}\n"), Thing::Text(t) => format!("text\t{}\n", escape(t)) }).collect()
    }
    /// Adds what isn't there yet. Returns how many were new.
    pub fn add(&mut self, things: Vec<Thing>) -> usize {
        let before = self.list.len();
        for thing in things {
            if !thing.value().trim().is_empty() && !self.list.iter().any(|e| e.thing == thing) { self.list.push(Entry { thing, on: false }) }
        }
        self.list.len() - before
    }
    pub fn click(&mut self, n: usize, ctrl: bool, shift: bool) {
        match self.anchor.filter(|a| shift && *a < self.list.len()) {
            Some(a) => for (i, e) in self.list.iter_mut().enumerate() { e.on = (a.min(n)..=a.max(n)).contains(&i) },
            None => {
                if ctrl { self.list[n].on = !self.list[n].on } else { for (i, e) in self.list.iter_mut().enumerate() { e.on = i == n } }
                self.anchor = Some(n);
            }
        }
    }
    pub fn all(&mut self) { for e in &mut self.list { e.on = true } }
    pub fn none(&mut self) { for e in &mut self.list { e.on = false } self.anchor = None; }
    pub fn selected(&self) -> usize { self.list.iter().filter(|e| e.on).count() }
    pub fn chosen(&self) -> Vec<Thing> { self.list.iter().filter(|e| e.on).map(|e| e.thing.clone()).collect() }
    pub fn remove(&mut self, n: usize) { self.list.remove(n); self.anchor = None; }
    pub fn remove_selected(&mut self) { self.list.retain(|e| !e.on); self.anchor = None; }
}

fn escape(s: &str) -> String { s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r") }
fn unescape(s: &str) -> String {
    let (mut out, mut it) = (String::with_capacity(s.len()), s.chars());
    while let Some(c) = it.next() {
        out.push(if c != '\\' { c } else { match it.next() { Some('n') => '\n', Some('r') => '\r', Some(o) => o, None => '\\' } });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shelf(n: usize) -> Shelf { let mut s = Shelf::default(); s.add((0..n).map(|i| Thing::File(format!("C:\\a\\{i}.txt"))).collect()); s }
    fn on(s: &Shelf) -> Vec<usize> { s.list.iter().enumerate().filter(|(_, e)| e.on).map(|(i, _)| i).collect() }
    #[test]
    fn saved_text_survives() {
        let mut s = shelf(1);
        s.add(vec![Thing::Text("a\\n b\r\nsecond\ttab".into()), Thing::Text("https://x.org/a".into()), Thing::Text("  ".into())]);
        assert_eq!(s.list.len(), 3);
        assert_eq!(Shelf::parse(&s.text()).list, s.list);
        assert_eq!(s.add(vec![Thing::File("C:\\a\\0.txt".into())]), 0);
    }
    #[test]
    fn selecting() {
        let mut s = shelf(6);
        s.click(1, false, false); s.click(4, false, true); assert_eq!(on(&s), [1, 2, 3, 4]);
        s.click(0, false, true); assert_eq!(on(&s), [0, 1]);
        s.click(3, true, false); s.click(0, true, false); assert_eq!(on(&s), [1, 3]);
        s.remove_selected(); assert_eq!(s.list.len(), 4);
        s.click(3, false, true); assert_eq!(on(&s), [3]);
        s.all(); assert_eq!(s.selected(), 4); s.none(); assert_eq!(s.selected(), 0);
    }
    #[test]
    fn names() {
        assert_eq!(Thing::File("C:\\x\\Budget.xlsx".into()).name(), "Budget.xlsx");
        assert_eq!(Thing::File("C:\\x\\Budget.xlsx".into()).note(), "XLSX file");
        assert_eq!(Thing::File("D:\\".into()).name(), "D:");
        assert_eq!(Thing::Text("\n  hello\nyou".into()).name(), "hello");
        assert!(Thing::Text("https://a.b/c".into()).is_link() && !Thing::Text("https://a b".into()).is_link());
    }
}
