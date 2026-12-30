//! Work that needs big Windows parts: reading text from a picture, and the speed test. Each run is a
//! short-lived second copy of this program, so the dock never holds on to the memory they use.
use std::ffi::c_void;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::{w, Result, HSTRING, PCWSTR, PWSTR};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, CreateWindowExW, GetSystemMetrics, PostMessageW, SM_CXSCREEN, SM_CYSCREEN, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP};

/// Part of a picture, as 32-bit pixels row by row.
pub struct Picture { pub w: usize, pub h: usize, pub pixels: Vec<u32> }

/// What a helper sends back to the dock.
pub enum News {
    Text(String),
    /// The text could not be read, and why.
    NoText(&'static str),
    Down(f32),
    Up(f32),
    SpeedDone { ok: bool },
    /// The look file the person chose to read or to write.
    Import(String),
    Export(String),
}

/// Sends news to the dock's window. The window takes the box over.
fn post(hwnd: isize, msg: u32, n: News) {
    let p = Box::into_raw(Box::new(n));
    unsafe {
        if PostMessageW(Some(HWND(hwnd as *mut c_void)), msg, WPARAM(0), LPARAM(p as isize)).is_err() { drop(Box::from_raw(p)) }
    }
}

fn copy_of_us(job: &str) -> std::io::Result<Command> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut c = Command::new(std::env::current_exe()?);
    c.arg(job).stdout(Stdio::piped()).creation_flags(NO_WINDOW);
    Ok(c)
}

pub fn read_text(hwnd: HWND, msg: u32, p: Picture) {
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let run = || -> std::io::Result<(String, i32)> {
            let mut c = copy_of_us("read-text")?.stdin(Stdio::piped()).spawn()?;
            let mut to = c.stdin.take().expect("stdin was asked for");
            to.write_all(&(p.w as u32).to_le_bytes())?;
            to.write_all(&(p.h as u32).to_le_bytes())?;
            to.write_all(&p.pixels.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
            drop(to);
            let mut s = String::new();
            c.stdout.take().expect("stdout was asked for").read_to_string(&mut s)?;
            Ok((s, c.wait()?.code().unwrap_or(1)))
        };
        post(hwnd, msg, match run() {
            Ok((s, 0)) if s.trim().is_empty() => News::NoText("No text found"),
            Ok((s, 0)) => News::Text(s.trim().to_string()),
            Ok((_, 2)) => News::NoText("No text reading language installed"),
            _ => News::NoText("Text not read"),
        });
    });
}

pub fn test_speed(hwnd: HWND, msg: u32) {
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let run = || -> std::io::Result<bool> {
            let mut c = copy_of_us("speed-test")?;
            if cfg!(feature = "sample") { c.args(std::env::var_os("LIGHTDOCK_TEST_SERVER")); }
            let mut c = c.spawn()?;
            let out = std::io::BufReader::new(c.stdout.take().expect("stdout was asked for"));
            for line in std::io::BufRead::lines(out) {
                match line?.split_once(' ').map(|(k, v)| (k.to_string(), v.parse())) {
                    Some((k, Ok(v))) if k == "down" => post(hwnd, msg, News::Down(v)),
                    Some((k, Ok(v))) if k == "up" => post(hwnd, msg, News::Up(v)),
                    _ => {}
                }
            }
            Ok(c.wait()?.success())
        };
        post(hwnd, msg, News::SpeedDone { ok: run().unwrap_or(false) });
    });
}

/// Asks for a look file. Windows' own file window loads a lot, so it too belongs to the second copy.
pub fn pick_file(hwnd: HWND, msg: u32, write: bool) {
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let run = || -> std::io::Result<String> {
            let c = copy_of_us(if write { "file-to-write" } else { "file-to-read" })?.spawn()?;
            // Lets the file window come to the front.
            unsafe { let _ = AllowSetForegroundWindow(c.id()); }
            Ok(String::from_utf8_lossy(&c.wait_with_output()?.stdout).trim().to_string())
        };
        match run() { Ok(p) if !p.is_empty() => post(hwnd, msg, if write { News::Export(p) } else { News::Import(p) }), _ => {} }
    });
}

fn file(write: bool) -> Option<()> {
    let mut path = [0u16; 2048];
    if write { for (a, b) in path.iter_mut().zip("My look.json".encode_utf16()) { *a = b } }
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32, lpstrFilter: w!("Dock look (*.json)\0*.json\0All files\0*.*\0"), lpstrFile: PWSTR(path.as_mut_ptr()), nMaxFile: path.len() as u32,
        lpstrTitle: if write { w!("Export look") } else { w!("Import look") }, lpstrDefExt: w!("json"), Flags: OFN_EXPLORER | OFN_HIDEREADONLY | if write { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST }, ..Default::default()
    };
    let ok = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // The dock's windows stay on top of everything, so the file window has to belong to one that does too.
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        o.hwndOwner = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("Static"), None, WS_POPUP, w / 4, h / 6, 1, 1, None, None, None, None).unwrap_or_default();
        if write { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) }
    };
    if !ok.as_bool() { return None }
    let end = path.iter().position(|c| *c == 0)?;
    std::io::stdout().write_all(String::from_utf16_lossy(&path[..end]).as_bytes()).ok()
}

/// The helper's own start. Returns its exit code, or None when this is the dock itself.
pub fn main() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    match args.next()?.as_str() {
        "read-text" => Some(match reader() { Ok(true) => 0, Ok(false) => 2, Err(_) => 1 }),
        "speed-test" => Some(speed(args.next()).is_none() as i32),
        "file-to-read" => Some(file(false).is_none() as i32),
        "file-to-write" => Some(file(true).is_none() as i32),
        _ => None,
    }
}

/// Ok(false) when Windows has no text reading language installed.
fn reader() -> std::result::Result<bool, Box<dyn std::error::Error>> {
    let mut b = Vec::new();
    std::io::stdin().read_to_end(&mut b)?;
    let n = |i: usize| b.get(i..i + 4).map_or(0, |v| u32::from_le_bytes(v.try_into().unwrap()) as usize);
    let (w, h) = (n(0), n(4));
    if w == 0 || h == 0 || b.len() != 8 + w * h * 4 { return Err("the picture is not complete".into()) }
    if cfg!(feature = "sample") {
        write!(std::io::stdout(), "Sample text {w} by {h}\nSecond line")?;
        return Ok(true);
    }
    let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() else { return Ok(false) };
    let most = OcrEngine::MaxImageDimension()? as usize;
    let (big, bw, bh) = enlarge(&b[8..], w, h, most);
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&CryptographicBuffer::CreateFromByteArray(&big)?, BitmapPixelFormat::Bgra8, bw as i32, bh as i32)?;
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    let lines: Vec<String> = found.Lines()?.into_iter().filter_map(|l| Some(l.Text().ok()?.to_string())).collect();
    std::io::stdout().write_all(lines.join("\r\n").as_bytes())?;
    Ok(true)
}

/// Doubles small pictures, smoothly, and adds a border: Windows reads small screen text badly without both.
fn enlarge(src: &[u8], w: usize, h: usize, most: usize) -> (Vec<u8>, usize, usize) {
    const EDGE: usize = 24;
    let k = if (w * 2 + EDGE * 2).max(h * 2 + EDGE * 2) <= most.min(4000) { 2 } else { 1 };
    let (bw, bh) = ((w * k + EDGE * 2).min(most), (h * k + EDGE * 2).min(most));
    let mut out = Vec::with_capacity(bw * bh * 4);
    // For each output place: the two source pixels it lies between, and how far along, in 256ths.
    let spot = |v: usize, size: usize| {
        let p = ((v as f32 - EDGE as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (size - 1) as f32);
        (p as usize, (p as usize + 1).min(size - 1), (p.fract() * 256.0) as u32)
    };
    let across: Vec<_> = (0..bw).map(|x| spot(x, w)).collect();
    for y in 0..bh {
        let (y0, y1, fy) = spot(y, h);
        for &(x0, x1, fx) in &across {
            for c in 0..3 {
                let at = |x: usize, y: usize| src[(y * w + x) * 4 + c] as u32;
                let top = at(x0, y0) * (256 - fx) + at(x1, y0) * fx;
                let low = at(x0, y1) * (256 - fx) + at(x1, y1) * fx;
                out.push(((top * (256 - fy) + low * fy) >> 16) as u8);
            }
            out.push(255);
        }
    }
    (out, bw, bh)
}

/// Each direction uses four connections at once and stops after this long or this much, whichever is first.
const LONGEST: Duration = Duration::from_secs(8);
const LINES: u64 = 4;
const DOWN_EACH: u64 = 8_000_000;
const UP_EACH: u64 = 4_000_000;

fn speed(test_server: Option<String>) -> Option<()> {
    let (host, port, tls) = match &test_server {
        Some(s) => { let (h, p) = s.split_once(':')?; (h.to_string(), p.parse().ok()?, false) }
        None => ("speed.cloudflare.com".to_string(), 443, true),
    };
    let host = HSTRING::from(host);
    println!("down {:.2}", measure(|n, stop| get(&host, port, tls, n, stop))?);
    println!("up {:.2}", measure(|n, stop| put(&host, port, tls, n, stop))?);
    Some(())
}

/// Megabits a second moved by `job` on every line together, leaving out the slow start.
fn measure(job: impl Fn(&AtomicU64, &AtomicBool) -> Result<()> + Sync) -> Option<f32> {
    let (moved, stop) = (AtomicU64::new(0), AtomicBool::new(false));
    let mut seen: Vec<(Instant, u64)> = Vec::new();
    let mut failed = 0;
    std::thread::scope(|s| {
        let all: Vec<_> = (0..LINES).map(|_| s.spawn(|| job(&moved, &stop))).collect();
        let start = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(20));
            let n = moved.load(Relaxed);
            if n > 0 { seen.push((Instant::now(), n)) }
            // Once one line is done the others no longer share the connection evenly, so stop counting there.
            if all.iter().any(|t| t.is_finished()) || start.elapsed() > LONGEST { break }
        }
        stop.store(true, Relaxed);
        failed = all.into_iter().map(|t| t.join()).filter(|r| !matches!(r, Ok(Ok(())))).count();
    });
    let (last, total) = *seen.last()?;
    let whole = last - seen[0].0;
    let (from, before) = *seen.iter().find(|(t, _)| *t - seen[0].0 >= whole / 5)?;
    let time = (last - from).as_secs_f32();
    (failed == 0 && time > 0.0).then(|| (total - before) as f32 * 8.0 / 1e6 / time)
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } } }
}
fn valid(h: *mut c_void) -> Result<Handle> {
    if h.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(h)) }
}

/// One open line to the server, used again for each request.
struct Line { connection: Handle, _session: Handle, tls: bool }

impl Line {
    fn open(host: &HSTRING, port: u16, tls: bool) -> Result<Line> {
        unsafe {
            let session = valid(WinHttpOpen(w!("LightDock"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
            WinHttpSetTimeouts(session.0, 5000, 5000, 10_000, 10_000)?;
            Ok(Line { connection: valid(WinHttpConnect(session.0, host, port, 0))?, _session: session, tls })
        }
    }
    fn ask(&self, verb: PCWSTR, path: &str, size: u32) -> Result<Handle> {
        let flags = if self.tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        unsafe {
            let r = valid(WinHttpOpenRequest(self.connection.0, verb, &HSTRING::from(path), None, None, std::ptr::null(), flags))?;
            WinHttpSendRequest(r.0, None, None, 0, size, 0)?;
            Ok(r)
        }
    }
}

fn answered(r: &Handle) -> Result<()> {
    unsafe {
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut size) = (0u32, 4);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as *mut c_void), &mut size, std::ptr::null_mut())?;
        if code == 200 { Ok(()) } else { Err(windows::core::Error::empty()) }
    }
}

/// Reads until the end, the stop sign, or an error, noting how much came.
fn drain(r: &Handle, b: &mut [u8], stop: &AtomicBool, note: impl Fn(u64)) -> Result<()> {
    while !stop.load(Relaxed) {
        let mut n = 0;
        unsafe { WinHttpReadData(r.0, b.as_mut_ptr() as *mut c_void, b.len() as u32, &mut n)?; }
        if n == 0 { break }
        note(n as u64);
    }
    Ok(())
}

fn get(host: &HSTRING, port: u16, tls: bool, moved: &AtomicU64, stop: &AtomicBool) -> Result<()> {
    let line = Line::open(host, port, tls)?;
    let r = line.ask(w!("GET"), &format!("/__down?bytes={DOWN_EACH}"), 0)?;
    answered(&r)?;
    drain(&r, &mut vec![0u8; 64 * 1024], stop, |n| { moved.fetch_add(n, Relaxed); })
}

/// Sends in pieces and counts each one only once the server says it has it: data that Windows has
/// merely queued would make the speed look higher than it is. Pieces grow while they go quickly.
fn put(host: &HSTRING, port: u16, tls: bool, moved: &AtomicU64, stop: &AtomicBool) -> Result<()> {
    let line = Line::open(host, port, tls)?;
    let mut b = vec![0u8; 32 * 1024];
    let (mut left, mut piece) = (UP_EACH, 64 * 1024);
    while left > 0 && !stop.load(Relaxed) {
        let size = piece.min(left);
        let start = Instant::now();
        let r = line.ask(w!("POST"), "/__up", size as u32)?;
        let mut rest = size;
        while rest > 0 {
            if stop.load(Relaxed) { return Ok(()) }
            let mut n = 0;
            unsafe { WinHttpWriteData(r.0, Some(b.as_ptr() as *const c_void), rest.min(b.len() as u64) as u32, &mut n)?; }
            rest -= n as u64;
        }
        answered(&r)?;
        moved.fetch_add(size, Relaxed);
        drain(&r, &mut b, stop, |_| {})?;
        left -= size;
        if start.elapsed() < Duration::from_millis(250) { piece = (piece * 2).min(1 << 20) }
    }
    Ok(())
}
