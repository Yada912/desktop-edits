//! Putting drawings on the screen as see-through windows, their shadows, and frosted glass.
use crate::draw::{rect, Canvas};
use windows::core::{s, w, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::*;

/// What every window of ours is made with.
pub const STYLE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_LAYERED.0);

/// Shows the top left `w` by `h` of a drawing in a window, and moves the window if told where.
pub fn show(hwnd: HWND, c: &Canvas, at: Option<(i32, i32)>, w: i32, h: i32) {
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
    let at = at.map(|(x, y)| POINT { x, y });
    unsafe { let _ = UpdateLayeredWindow(hwnd, None, at.as_ref().map(|p| p as *const _), Some(&SIZE { cx: w, cy: h }), Some(c.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA); }
}

pub fn register(module: HINSTANCE) {
    extern "system" fn quiet(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(quiet), hInstance: module, lpszClassName: w!("LightDockShadow"), ..Default::default() }); }
}

/// A soft edge around a window, in a window of its own that clicks go through. Gone when dropped.
pub struct Shadow(HWND);

impl Shadow {
    pub fn around(of: Option<HWND>, r: RECT, radius: i32, size: i32, rgb: u32) -> Option<Shadow> {
        if size <= 0 || rgb >> 24 == 255 { return None }
        let (w, h, down) = (r.right - r.left, r.bottom - r.top, size / 4);
        let c = Canvas::new(w + size * 2, h + size * 2 + down, 96, "", &[])?;
        // Only the ring outside the window: a see-through window must not show a shadow behind itself.
        let q = radius.min(w / 2).min(h / 2) as f32;
        let far = |x: i32, y: i32, down: i32| {
            let half = |v: i32, size: i32| (v as f32 + 0.5 - size as f32 / 2.0).abs() - size as f32 / 2.0 + q;
            let (dx, dy) = (half(x, w), half(y - down, h));
            dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - q
        };
        let solid = (255 - (rgb >> 24)) as f32;
        c.each(rect(0, 0, c.w, c.h), |x, y, p| {
            let (x, y) = (x - size, y - size);
            let outside = (far(x, y, 0) + 0.5).clamp(0.0, 1.0);
            let k = (1.0 - far(x, y, down).max(0.0) / size as f32).max(0.0);
            let a = outside * k * k * solid / 255.0;
            let one = |s: u32| (((rgb >> s & 255) as f32) * a) as u32;
            *p = ((a * 255.0) as u32) << 24 | one(16) << 16 | one(8) << 8 | one(0);
        });
        unsafe {
            let hwnd = CreateWindowExW(STYLE | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, w!("LightDockShadow"), None, WS_POPUP, r.left - size, r.top - size, c.w, c.h, None, None, Some(GetModuleHandleW(None).ok()?.into()), None).ok()?;
            show(hwnd, &c, None, c.w, c.h);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            // Right under its own window, so that it never falls on another window of ours lying above.
            let _ = SetWindowPos(hwnd, of, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            Some(Shadow(hwnd))
        }
    }
}

impl Drop for Shadow {
    fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.0); } }
}

/// Blurs what is behind a window. Windows has no public call for this kind of window; this is the one the
/// taskbar uses, so it is looked up by name and quietly does nothing where it is missing.
pub fn glass(hwnd: HWND, on: bool, round: bool) {
    #[repr(C)]
    struct Accent { state: u32, flags: u32, colour: u32, animation: u32 }
    #[repr(C)]
    struct Data { what: u32, data: *const Accent, size: usize }
    unsafe {
        let Ok(user) = GetModuleHandleW(w!("user32.dll")) else { return };
        let Some(f) = GetProcAddress(user, s!("SetWindowCompositionAttribute")) else { return };
        // Its signature has been the same since Windows 7.
        let f: extern "system" fn(HWND, *const Data) -> BOOL = std::mem::transmute(f);
        let a = Accent { state: if on { 3 } else { 0 }, flags: 0, colour: 0, animation: 0 };
        let _ = f(hwnd, &Data { what: 19, data: &a, size: size_of::<Accent>() });
        // The blur fills the window's whole box, so Windows has to round it. Without it, we draw the corners.
        let corner = if on && round { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const _, 4);
    }
}
