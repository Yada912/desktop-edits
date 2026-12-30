//! Drawing into one memory bitmap. Icons are short line paths on a 24 by 24 grid,
//! smoothed here, so no graphics library or icon font has to be loaded.
//! Colours are 0xTTRRGGBB, where TT is how see-through they are. The bitmap keeps what Windows wants for
//! see-through windows: each pixel's colour already multiplied by how solid it is.
use std::cell::{Cell, RefCell};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;

pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    fonts: Vec<(HFONT, i32)>,
    old: (HGDIOBJ, HGDIOBJ),
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
    /// Nothing is drawn outside this.
    clip: Cell<RECT>,
    /// Icon lines, in hundredths of their normal thickness.
    pub thick: i32,
    /// Where text is drawn first, to see which parts of each pixel it covers.
    scratch: RefCell<Option<Box<Canvas>>>,
}

pub fn bgr(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16 & 0xff)
}

/// Lays a colour over a pixel, covering part `k` of it.
fn over(under: u32, c: u32, k: f32) -> u32 {
    let a = k * (255 - (c >> 24)) as f32 / 255.0;
    if a >= 1.0 { return c & 0xFFFFFF | 0xFF00_0000 }
    let one = |s: u32, v: u32| ((under >> s & 255) as f32 * (1.0 - a) + v as f32 * a + 0.5) as u32;
    one(24, 255) << 24 | one(16, c >> 16 & 255) << 16 | one(8, c >> 8 & 255) << 8 | one(0, c & 255)
}

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

impl Canvas {
    /// `fonts` lists sizes and weights; text calls pick one by its place in the list.
    pub fn new(w: i32, h: i32, dpi: u32, face: &str, fonts: &[(i32, i32)]) -> Option<Canvas> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let face: Vec<u16> = face.encode_utf16().chain([0]).collect();
            let old = SelectObject(dc, bitmap.into());
            let mut first = HGDIOBJ::default();
            let fonts: Vec<(HFONT, i32)> = fonts.iter().enumerate().map(|(n, (size, weight))| {
                let f = CreateFontW(-((size * dpi as i32 + 48) / 96), 0, 0, 0, *weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, PCWSTR(face.as_ptr()));
                let was = SelectObject(dc, f.into());
                if n == 0 { first = was }
                let mut m = TEXTMETRICW::default();
                let _ = GetTextMetricsW(dc, &mut m);
                (f, m.tmHeight)
            }).collect();
            SetBkMode(dc, TRANSPARENT);
            Some(Canvas { dc, bitmap, fonts, old: (old, first), bits: bits as *mut u32, w, h, clip: Cell::new(rect(0, 0, w, h)), thick: 100, scratch: RefCell::new(None) })
        }
    }

    /// Limits drawing to one part, or to nothing less than the whole with None.
    pub fn clip(&self, r: Option<RECT>) {
        let r = r.unwrap_or(rect(0, 0, self.w, self.h));
        self.clip.set(RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(self.w), bottom: r.bottom.min(self.h) });
    }

    /// The part of a box that can be drawn on now.
    pub fn seen(&self, r: RECT) -> Option<RECT> {
        let c = self.clip.get();
        let r = RECT { left: r.left.max(c.left), top: r.top.max(c.top), right: r.right.min(c.right), bottom: r.bottom.min(c.bottom) };
        (r.left < r.right && r.top < r.bottom).then_some(r)
    }

    /// Empties a part completely.
    pub fn clear(&self, r: RECT) { self.each(r, |_, _, p| *p = 0); }

    pub fn fill(&self, r: RECT, rgb: u32) {
        self.each(r, |_, _, p| *p = over(*p, rgb, 1.0));
    }

    /// A window's own background, with its border. Everything that was there before is gone.
    pub fn ground(&self, r: RECT, radius: i32, rgb: u32, border: i32, line: u32) {
        if radius <= 0 && rgb >> 24 == 0 {
            // The usual bar: one plain colour, so there is nothing to blend.
            self.each(r, |_, _, p| *p = rgb | 0xFF00_0000);
            return self.outline(r, 0, border, line);
        }
        self.clear(r);
        self.round(r, radius, rgb);
        self.outline(r, radius, border, line);
        // Windows lets clicks through where nothing is drawn, so even a fully clear background is a tiny bit solid.
        self.each(r, |_, _, p| if *p >> 24 == 0 { *p = 0x0100_0000 });
    }

    pub fn each(&self, r: RECT, mut f: impl FnMut(i32, i32, &mut u32)) {
        unsafe { let _ = GdiFlush(); }
        self.dots(r, &mut f);
    }

    /// The same, for calls that come many at a time with no text drawn in between.
    fn dots(&self, r: RECT, mut f: impl FnMut(i32, i32, &mut u32)) {
        let c = self.clip.get();
        for y in r.top.max(c.top)..r.bottom.min(c.bottom) {
            for x in r.left.max(c.left)..r.right.min(c.right) {
                // Inside the bitmap: `clip` never reaches outside it.
                f(x, y, unsafe { &mut *self.bits.add((y * self.w + x) as usize) });
            }
        }
    }

    /// One pixel's colour, or black outside the bitmap.
    pub fn pixel(&self, x: i32, y: i32) -> u32 {
        if !(0..self.w).contains(&x) || !(0..self.h).contains(&y) { return 0 }
        unsafe { *self.bits.add((y * self.w + x) as usize) & 0xFFFFFF }
    }

    /// A smooth straight line.
    pub fn line(&self, a: (i32, i32), b: (i32, i32), wide: f32, rgb: u32) {
        unsafe { let _ = GdiFlush(); }
        let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
        let long = dx.hypot(dy).max(1.0);
        let reach = wide / 2.0 + 0.5;
        let (low, high) = (a.0.min(b.0), a.0.max(b.0));
        // Row by row, looking only at the few pixels near the line.
        for y in a.1.min(b.1)..a.1.max(b.1) {
            let mid = a.0 as f32 + (y as f32 + 0.5 - a.1 as f32) * dx / dy;
            let half = reach * long / dy.abs() + 1.0;
            let r = RECT { left: ((mid - half) as i32).max(low), top: y, right: ((mid + half) as i32 + 1).min(high), bottom: y + 1 };
            self.dots(r, |x, _, p| {
                let far = ((x as f32 + 0.5 - mid) * dy / long).abs();
                let k = (reach - far).clamp(0.0, 1.0);
                if k > 0.0 { *p = over(*p, rgb, k) }
            });
        }
    }

    /// Part of a circle, from pointing right up to `degrees` above that.
    pub fn arc(&self, mid: (i32, i32), radius: i32, degrees: f32, rgb: u32) {
        self.each(RECT { left: mid.0, top: mid.1 - radius - 2, right: mid.0 + radius + 2, bottom: mid.1 }, |x, y, p| {
            let (dx, dy) = ((x - mid.0) as f32 + 0.5, (mid.1 - y) as f32 - 0.5);
            let k = (1.25 - (dx.hypot(dy) - radius as f32).abs()).clamp(0.0, 1.0);
            if k > 0.0 && dy.atan2(dx).to_degrees() <= degrees { *p = over(*p, rgb, k) }
        });
    }

    /// A line graph with a faint fill. `at` gives the height, 0 to 1, for a place from 0 to 1 across,
    /// or None where there is nothing yet.
    pub fn graph(&self, r: RECT, wide: f32, rgb: u32, at: impl Fn(f32) -> Option<f32>) {
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let y = |x: i32| at((x - r.left) as f32 / (w - 1.0)).map(|v| r.top as f32 + 1.0 + (h - 2.0) * (1.0 - v));
        let line: Vec<Option<(f32, f32)>> = (r.left..r.right).map(|x| {
            let here = y(x)?;
            let slope = (y(x + 1).unwrap_or(here) - y(x - 1).unwrap_or(here)) / 2.0;
            Some((here, (1.0 + slope * slope).sqrt()))
        }).collect();
        self.each(r, |x, y, p| {
            let Some((top, steep)) = line[(x - r.left) as usize] else { return };
            let from = y as f32 + 0.5 - top;
            if from > 0.0 { *p = over(*p, rgb, 0.14) }
            let a = (wide / 2.0 + 0.5 - from.abs() / steep).clamp(0.0, 1.0);
            if a > 0.0 { *p = over(*p, rgb, a) }
        });
    }

    /// A filled box with smooth round corners.
    pub fn round(&self, r: RECT, radius: i32, rgb: u32) {
        let radius = radius.min((r.right - r.left) / 2).min((r.bottom - r.top) / 2).max(0);
        self.boxed(r, radius, rgb, |d| 0.5 - d);
    }

    /// The same box as a thin outline, `wide` pixels across.
    pub fn outline(&self, r: RECT, radius: i32, wide: i32, rgb: u32) {
        if wide <= 0 { return }
        let radius = radius.min((r.right - r.left) / 2).min((r.bottom - r.top) / 2).max(0);
        self.boxed(r, radius, rgb, |d| (0.5 - d).min(d + wide as f32 + 0.5));
    }

    /// `cover` turns the distance outside the box's edge into how solid the pixel is.
    fn boxed(&self, r: RECT, radius: i32, rgb: u32, cover: impl Fn(f32) -> f32) {
        let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
        let q = radius as f32;
        let (hw, hh) = ((r.right - r.left) as f32 / 2.0 - q, (r.bottom - r.top) as f32 / 2.0 - q);
        self.each(r, |x, y, p| {
            let (dx, dy) = ((x as f32 + 0.5 - cx).abs() - hw, (y as f32 + 0.5 - cy).abs() - hh);
            let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - q;
            let a = cover(d).clamp(0.0, 1.0);
            if a > 0.0 {
                *p = over(*p, rgb, a);
            }
        });
    }

    pub fn width(&self, font: usize, s: &str) -> i32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            SelectObject(self.dc, self.fonts[font].0.into());
            let _ = GetTextExtentPoint32W(self.dc, &u, &mut size);
        }
        size.cx
    }

    pub fn height(&self, font: usize) -> i32 { self.fonts[font].1 }

    /// One line, centred top to bottom, and cut short with dots if it doesn't fit. Never cut off at the
    /// top or bottom, even in a place that is lower than the letters.
    pub fn text(&self, font: usize, s: &str, r: RECT, rgb: u32) {
        let high = self.fonts[font].1;
        let (top, c) = ((r.top + r.bottom - high) / 2, self.clip.get());
        if s.is_empty() || r.right <= r.left || top >= c.bottom || top + high <= c.top || r.left >= c.right { return }
        let full = self.width(font, s);
        let wide = (r.right - r.left).min(full + 4);
        // A lone ".." says nothing.
        if full > wide && wide < high * 2 { return }
        let mut slot = self.scratch.borrow_mut();
        if slot.as_ref().is_none_or(|t| t.w < wide || t.h < high) {
            let (w, h) = slot.take().map_or((0, 0), |t| (t.w, t.h));
            *slot = Canvas::new(wide.max(w).max(256), high.max(h), 96, "", &[]).map(Box::new);
        }
        let Some(t) = slot.as_ref() else { return };
        // Windows may write its dots past the end, so leave it room.
        let n = s.encode_utf16().count();
        let mut u: Vec<u16> = s.encode_utf16().chain([0; 4]).collect();
        let mut place = rect(0, 0, wide, high);
        t.clear(place);
        unsafe {
            let was = SelectObject(t.dc, self.fonts[font].0.into());
            SetTextColor(t.dc, COLORREF(0xFFFFFF));
            DrawTextW(t.dc, &mut u[..n], &mut place, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | if full > wide { DT_END_ELLIPSIS } else { DT_NOCLIP });
            SelectObject(t.dc, was);
        }
        let part = |v: u32, s: u32| (v >> s & 255) as f32 / 255.0;
        let solid = (255 - (rgb >> 24)) as f32 / 255.0;
        self.each(rect(r.left, top, wide, high), |x, y, p| {
            let k = t.pixel(x - r.left, y - top);
            if k == 0 { return }
            if *p >> 24 == 255 {
                // Red, green and blue are covered separately, which is what makes small letters sharp.
                let one = |s: u32| { let a = part(k, s) * solid; ((*p >> s & 255) as f32 * (1.0 - a) + (rgb >> s & 255) as f32 * a + 0.5) as u32 };
                *p = 0xFF00_0000 | one(16) << 16 | one(8) << 8 | one(0);
            } else {
                *p = over(*p, rgb, (part(k, 16) + part(k, 8) + part(k, 0)) / 3.0);
            }
        });
    }

    /// `path` holds lines of x,y pairs; a line ends at `;`.
    pub fn icon(&self, path: &str, left: i32, top: i32, size: i32, rgb: u32) {
        let k = size as f32 / 24.0;
        let mut lines: Vec<[f32; 4]> = Vec::new();
        for part in path.split(';') {
            let n: Vec<f32> = part.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            for q in n.windows(4).step_by(2) {
                lines.push([q[0] * k, q[1] * k, q[2] * k, q[3] * k]);
            }
        }
        let half = (0.85 * k * self.thick as f32 / 100.0).max(0.4);
        self.each(RECT { left, top, right: left + size, bottom: top + size }, |x, y, p| {
            let (px, py) = ((x - left) as f32 + 0.5, (y - top) as f32 + 0.5);
            let d = lines.iter().map(|l| {
                let (dx, dy) = (l[2] - l[0], l[3] - l[1]);
                let t = (((px - l[0]) * dx + (py - l[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                (px - l[0] - t * dx).hypot(py - l[1] - t * dy)
            }).fold(f32::MAX, f32::min);
            let a = (half + 0.5 - d).clamp(0.0, 1.0);
            if a > 0.0 {
                *p = over(*p, rgb, a);
            }
        });
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old.0);
            if !self.old.1.is_invalid() { SelectObject(self.dc, self.old.1); }
            let _ = DeleteObject(self.bitmap.into());
            for f in &self.fonts {
                let _ = DeleteObject(f.0.into());
            }
            let _ = DeleteDC(self.dc);
        }
    }
}
