//! A stand-in for another program, for testing drags in both directions.
//! Press the mouse in it to drag two files out; it prints whatever is dropped on it.
#[path = "../src/drag.rs"] mod drag;
#[allow(dead_code)] #[path = "../src/store.rs"] mod store;
use store::Thing;
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Ole::OleInitialize};
use windows::Win32::UI::WindowsAndMessaging::*;

struct Print;
impl drag::Drops for Print {
    fn over(&self, _: i32, _: i32) -> bool { true }
    fn leave(&self) {}
    fn take(&self, t: Vec<Thing>) { println!("dropped {t:?}") }
}
extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN => drag::send(&[Thing::File(r"C:\Test\Budget.xlsx".into()), Thing::File(r"C:\Test\Größe 雪.pdf".into())]),
        WM_RBUTTONUP => { let _ = drag::copy(h, &[Thing::Text("https://example.org/page".into())]); }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
fn main() -> Result<()> {
    unsafe {
        OleInitialize(None)?;
        let m = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: m.into(), lpszClassName: w!("Pal"), ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOPMOST, w!("Pal"), w!("Pal"), WS_POPUP | WS_VISIBLE, 40, 300, 160, 120, None, None, Some(m.into()), None)?;
        drag::accept(h, Print)?;
        let mut g = MSG::default();
        while GetMessageW(&mut g, None, 0, 0).as_bool() { DispatchMessageW(&g); }
    }
    Ok(())
}
