//! Drawing into one memory bitmap. Icons are short line paths on a 24 by 24 grid,
//! smoothed here, so no graphics library or icon font has to be loaded.
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;

pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    fonts: Vec<HFONT>,
    old: (HGDIOBJ, HGDIOBJ),
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

pub fn bgr(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16)
}

fn mix(under: u32, over: u32, a: f32) -> u32 {
    let c = |s: u32| ((under >> s & 255) as f32 * (1.0 - a) + (over >> s & 255) as f32 * a) as u32;
    c(16) << 16 | c(8) << 8 | c(0)
}

impl Canvas {
    /// `fonts` lists sizes and weights; text calls pick one by its place in the list.
    pub fn new(w: i32, h: i32, dpi: u32, fonts: &[(i32, i32)]) -> Option<Canvas> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let fonts: Vec<HFONT> = fonts.iter().map(|(size, weight)| CreateFontW(-((size * dpi as i32 + 48) / 96), 0, 0, 0, *weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))).collect();
            let old = (SelectObject(dc, bitmap.into()), SelectObject(dc, fonts[0].into()));
            SetBkMode(dc, TRANSPARENT);
            Some(Canvas { dc, bitmap, fonts, old, bits: bits as *mut u32, w, h })
        }
    }

    pub fn fill(&self, r: RECT, rgb: u32) {
        self.each(r, |_, _, p| *p = rgb);
    }

    pub fn each(&self, r: RECT, mut f: impl FnMut(i32, i32, &mut u32)) {
        unsafe { let _ = GdiFlush(); }
        self.dots(r, &mut f);
    }

    /// The same, for calls that come many at a time with no text drawn in between.
    fn dots(&self, r: RECT, mut f: impl FnMut(i32, i32, &mut u32)) {
        for y in r.top.max(0)..r.bottom.min(self.h) {
            for x in r.left.max(0)..r.right.min(self.w) {
                // Inside the bitmap: x and y are limited to its size just above.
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
                if k > 0.0 { *p = mix(*p, rgb, k) }
            });
        }
    }

    /// Part of a circle, from pointing right up to `degrees` above that.
    pub fn arc(&self, mid: (i32, i32), radius: i32, degrees: f32, rgb: u32) {
        self.each(RECT { left: mid.0, top: mid.1 - radius - 2, right: mid.0 + radius + 2, bottom: mid.1 }, |x, y, p| {
            let (dx, dy) = ((x - mid.0) as f32 + 0.5, (mid.1 - y) as f32 - 0.5);
            let k = (1.25 - (dx.hypot(dy) - radius as f32).abs()).clamp(0.0, 1.0);
            if k > 0.0 && dy.atan2(dx).to_degrees() <= degrees { *p = mix(*p, rgb, k) }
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
            if from > 0.0 { *p = mix(*p, rgb, 0.14) }
            let a = (wide / 2.0 + 0.5 - from.abs() / steep).clamp(0.0, 1.0);
            if a > 0.0 { *p = mix(*p, rgb, a) }
        });
    }

    /// A filled box with smooth round corners.
    pub fn round(&self, r: RECT, radius: i32, rgb: u32) {
        self.boxed(r, radius, rgb, |d| 0.5 - d);
    }

    /// The same box as a thin outline, `wide` pixels across.
    pub fn outline(&self, r: RECT, radius: i32, wide: i32, rgb: u32) {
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
                *p = if a >= 1.0 { rgb } else { mix(*p, rgb, a) };
            }
        });
    }

    pub fn width(&self, font: usize, s: &str) -> i32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            SelectObject(self.dc, self.fonts[font].into());
            let _ = GetTextExtentPoint32W(self.dc, &u, &mut size);
        }
        size.cx
    }

    /// One line, centred top to bottom, and cut short with dots if it doesn't fit.
    pub fn text(&self, font: usize, s: &str, mut r: RECT, rgb: u32) {
        if s.is_empty() {
            return; // an empty list has no real address to hand to Windows
        }
        // Windows may write its dots past the end, so leave it room.
        let n = s.encode_utf16().count();
        let mut u: Vec<u16> = s.encode_utf16().chain([0; 4]).collect();
        unsafe {
            SelectObject(self.dc, self.fonts[font].into());
            SetTextColor(self.dc, bgr(rgb));
            DrawTextW(self.dc, &mut u[..n], &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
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
        let half = (0.85 * k).max(0.55);
        self.each(RECT { left, top, right: left + size, bottom: top + size }, |x, y, p| {
            let (px, py) = ((x - left) as f32 + 0.5, (y - top) as f32 + 0.5);
            let d = lines.iter().map(|l| {
                let (dx, dy) = (l[2] - l[0], l[3] - l[1]);
                let t = (((px - l[0]) * dx + (py - l[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                (px - l[0] - t * dx).hypot(py - l[1] - t * dy)
            }).fold(f32::MAX, f32::min);
            let a = (half + 0.5 - d).clamp(0.0, 1.0);
            if a > 0.0 {
                *p = mix(*p, rgb, a);
            }
        });
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old.0);
            SelectObject(self.dc, self.old.1);
            let _ = DeleteObject(self.bitmap.into());
            for f in &self.fonts {
                let _ = DeleteObject((*f).into());
            }
            let _ = DeleteDC(self.dc);
        }
    }
}
