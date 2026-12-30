//! Every reading the dock shows. Each one is a direct Windows call; nothing here
//! uses performance counters, and nothing sends data over the network.
use crate::gpu::Gpu;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry2, MIB_IF_ROW2};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
use windows::Win32::System::IO::DeviceIoControl;

/// Slow readings (temperatures, which network is in use) are refreshed this often.
const SLOW_MS: u64 = 10_000;

/// The last readings of one thing, oldest first, for its graph.
#[derive(Default)]
pub struct Past(Vec<f32>);

impl Past {
    pub const LEN: usize = 60;
    fn push(&mut self, v: f32) {
        if self.0.capacity() == 0 { self.0.reserve_exact(Self::LEN) }
        if self.0.len() == Self::LEN { self.0.remove(0); }
        self.0.push(v);
    }
    pub fn list(&self) -> &[f32] { &self.0 }
}

/// Which optional things the bar or an open page needs. The rest are not read at all.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Need { pub cpu_temp: bool, pub ssd: bool, pub ssd_temp: bool, pub gpu: bool, pub gpu_temp: bool, pub net: bool }

#[derive(Default)]
pub struct History { pub cpu: Past, pub ram: Past, pub up: Past, pub down: Past, pub ssd: Past, pub gpu: Past, pub battery: Past }

#[derive(Default)]
pub struct Readings {
    pub cpu: Option<u32>,
    pub cpu_temp: Option<i32>,
    pub ram: u32,
    pub ram_used: u64,
    pub up: u64,
    pub down: u64,
    pub ssd_temp: Option<i32>,
    pub ssd: Option<u32>,
    /// Bytes a second read from and written to the SSD.
    pub ssd_read: u64,
    pub ssd_write: u64,
    pub gpu: Option<u32>,
    pub gpu_temp: Option<i32>,
    pub battery: Option<(u32, bool)>,
    /// This program's own use: memory in bytes, and CPU in tenths of a percent of the whole laptop.
    pub own: (usize, u32),
}

pub struct Reader {
    pub now: Readings,
    pub past: History,
    cpu_last: Option<(u64, u64)>,
    own_last: Option<(u64, u64)>,
    net_last: Option<(u32, u64, u64, u64)>,
    net_index: u32,
    slow_at: Option<u64>,
    asus: Option<HANDLE>,
    disk: Option<HANDLE>,
    disk_last: Option<DISK_PERFORMANCE>,
    gpu: Option<Gpu>,
    battery_at: Option<u64>,
}

pub fn open(path: PCWSTR, access: u32) -> Option<HANDLE> {
    unsafe { CreateFileW(path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None).ok() }
}

impl Reader {
    pub fn new() -> Self {
        Reader {
            now: Readings::default(),
            past: History::default(),
            disk_last: None,
            gpu: None,
            battery_at: None,
            cpu_last: None,
            own_last: None,
            net_last: None,
            net_index: 0,
            slow_at: None,
            // ASUS's own driver. Everything is read from it, except the charge limit when its button is used.
            asus: open(w!(r"\\.\ATKACPI"), GENERIC_READ.0 | GENERIC_WRITE.0),
            // No read or write access is asked for, so this works without admin rights.
            disk: open(w!(r"\\.\PhysicalDrive0"), 0),
        }
    }

    /// Reads everything that changes quickly, and the slow values when they are due.
    pub fn tick(&mut self, need: Need, soon: bool) {
        let t = unsafe { GetTickCount64() };
        if soon || self.slow_at.is_none_or(|s| t - s >= SLOW_MS) {
            self.slow_at = Some(t);
            self.now.cpu_temp = self.asus.filter(|_| need.cpu_temp).and_then(asus_cpu_temp);
            self.now.ssd_temp = self.disk.filter(|_| need.ssd_temp).and_then(disk_temp);
            if need.gpu && self.gpu.is_none() { self.gpu = Gpu::open() }
            self.now.gpu_temp = self.gpu.as_ref().filter(|_| need.gpu_temp).and_then(Gpu::temp);
            let mut i = 0;
            // Asks the local routing table which adapter leads to the internet.
            self.net_index = if need.net && unsafe { GetBestInterface(0x0101_0101, &mut i) } == 0 { i } else { 0 };
        }
        self.cpu();
        self.ram();
        if need.net { self.net(t) }
        if need.ssd { self.ssd() }
        if need.gpu {
            match self.gpu.as_mut().map(|g| g.busy(t)) {
                Some(Some(v)) => self.now.gpu = v,
                _ => (self.gpu, self.now.gpu) = (None, None),
            }
        } else {
            self.gpu = None;
        }
        self.own();
        if cfg!(feature = "sample") { self.sample(t) }
        let (n, p) = (&self.now, &mut self.past);
        if let Some(v) = n.cpu { p.cpu.push(v as f32) }
        p.ram.push(n.ram as f32);
        if need.net { p.up.push(n.up as f32); p.down.push(n.down as f32); }
        if let (true, Some(v)) = (need.ssd, n.ssd) { p.ssd.push(v as f32) }
        if let (true, Some(v)) = (need.gpu, n.gpu) { p.gpu.push(v as f32) }
        if let Some((v, _)) = n.battery {
            if self.battery_at.is_none_or(|a| t - a >= 60_000) { self.battery_at = Some(t); p.battery.push(v as f32) }
        }
    }

    /// Starts afresh after a pause, so the graphs don't join up across the gap.
    pub fn restart(&mut self) {
        let battery = std::mem::take(&mut self.past.battery);
        self.past = History { battery, ..Default::default() };
        (self.cpu_last, self.own_last, self.net_last, self.disk_last, self.gpu) = (None, None, None, None, None);
    }

    /// Made-up values for looking at the design where there is no such hardware. Never in the real build.
    fn sample(&mut self, t: u64) {
        let wave = |k: u64, lo: u32, hi: u32| lo + (((t / 700 * k) % 97) as u32 * (hi - lo)) / 97;
        let n = &mut self.now;
        (n.cpu_temp, n.ssd_temp, n.gpu_temp) = (Some(63), Some(48), Some(65));
        (n.gpu, n.ssd, n.ssd_read, n.ssd_write) = (Some(wave(13, 2, 30)), Some(wave(29, 0, 12)), 3_200_000, 400_000);
        n.battery = Some((78, true));
    }

    fn ssd(&mut self) {
        let mut out = [0u8; size_of::<DISK_PERFORMANCE>()];
        let new = self.disk.and_then(|h| control(h, IOCTL_DISK_PERFORMANCE, &[], &mut out)).filter(|n| *n == out.len());
        let new: Option<DISK_PERFORMANCE> = new.map(|_| unsafe { std::ptr::read_unaligned(out.as_ptr() as *const _) });
        self.now.ssd = None;
        if let (Some(a), Some(b)) = (&self.disk_last, &new) {
            let t = b.QueryTime - a.QueryTime;
            if t > 0 {
                let rate = |a: i64, b: i64| ((b - a).max(0) as f64 * 1e7 / t as f64) as u64;
                self.now.ssd = Some((100 - (b.IdleTime - a.IdleTime) * 100 / t).clamp(0, 100) as u32);
                (self.now.ssd_read, self.now.ssd_write) = (rate(a.BytesRead, b.BytesRead), rate(a.BytesWritten, b.BytesWritten));
            }
        }
        self.disk_last = new;
    }

    pub fn gpu_memory(&self) -> u64 { self.gpu.as_ref().map_or(0, Gpu::memory) }

    /// CPU fan speed in turns a minute.
    pub fn fan(&self) -> Option<i32> {
        let raw = asus_read(self.asus?, 0x0011_0013)?;
        let v = raw & 0xFFFF;
        (raw >= 0 && v <= 120).then_some(v * 100)
    }

    pub fn can_limit_charge(&self) -> bool { self.asus.is_some() || cfg!(feature = "sample") }

    /// Sets the charge limit in ASUS's driver. Only ever 80 or 100.
    pub fn limit_charge(&self, percent: u8) -> bool {
        const LIMIT: u32 = 0x0012_0057;
        if cfg!(feature = "sample") { return true }
        matches!(percent, 80 | 100) && self.asus.and_then(|h| asus(h, ASUS_SET, LIMIT, percent as u32)) == Some(1)
    }

    fn cpu(&mut self) {
        let (mut idle, mut kernel, mut user) = Default::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return;
        }
        let (idle, total) = (ticks(idle), ticks(kernel) + ticks(user)); // kernel time includes idle time
        if let Some((i, a)) = self.cpu_last {
            let (di, da) = (idle.saturating_sub(i), total.saturating_sub(a));
            if da > 0 {
                self.now.cpu = Some(((da.saturating_sub(di)) * 100).div_ceil(da).min(100) as u32);
            }
        }
        self.cpu_last = Some((idle, total));
    }

    fn own(&mut self) {
        let (mut made, mut ended, mut kernel, mut user) = Default::default();
        let Some((_, total)) = self.cpu_last else { return };
        if unsafe { GetProcessTimes(GetCurrentProcess(), &mut made, &mut ended, &mut kernel, &mut user) }.is_err() {
            return;
        }
        let used = ticks(kernel) + ticks(user);
        if let Some((u, a)) = self.own_last {
            if total > a {
                self.now.own.1 = ((used.saturating_sub(u) * 1000 + (total - a) / 2) / (total - a)) as u32;
            }
        }
        self.own_last = Some((used, total));
        self.now.own.0 = own_memory();
    }

    fn ram(&mut self) {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            self.now.ram = m.dwMemoryLoad;
            self.now.ram_used = m.ullTotalPhys - m.ullAvailPhys;
        }
    }

    fn net(&mut self, t: u64) {
        let mut row: MIB_IF_ROW2 = unsafe { zeroed() };
        row.InterfaceIndex = self.net_index;
        if self.net_index == 0 || unsafe { GetIfEntry2(&mut row) }.0 != 0 {
            (self.now.up, self.now.down, self.net_last) = (0, 0, None);
            return;
        }
        if let Some((index, at, sent, received)) = self.net_last {
            if index == self.net_index && t > at {
                let rate = |a: u64, b: u64| a.saturating_sub(b) * 8000 / (t - at);
                self.now.up = rate(row.OutOctets, sent);
                self.now.down = rate(row.InOctets, received);
            }
        }
        self.net_last = Some((self.net_index, t, row.OutOctets, row.InOctets));
    }

    /// Called when Windows says the battery changed, not on the timer.
    pub fn battery(&mut self) {
        let mut s = SYSTEM_POWER_STATUS::default();
        let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
        self.now.battery = (ok && s.BatteryLifePercent <= 100 && s.BatteryFlag & 128 == 0).then_some((s.BatteryLifePercent as u32, s.ACLineStatus == 1));
    }
}

fn ticks(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

pub fn control(h: HANDLE, code: u32, input: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut n = 0;
    unsafe { DeviceIoControl(h, code, Some(input.as_ptr() as *const c_void), input.len() as u32, Some(out.as_mut_ptr() as *mut c_void), out.len() as u32, Some(&mut n), None) }.ok()?;
    Some(n as usize)
}

const ASUS_GET: u32 = 0x5354_5344;
const ASUS_SET: u32 = 0x5356_4544;

fn asus_request(what: u32, device: u32, value: u32) -> Vec<u8> {
    [what, 8, device, value].map(u32::to_le_bytes).concat()
}

/// One request to the ASUS driver, in the form G-Helper uses. Untested on this laptop model.
fn asus(h: HANDLE, what: u32, device: u32, value: u32) -> Option<i32> {
    let mut out = [0u8; 16];
    control(h, 0x0022_240C, &asus_request(what, device, value), &mut out)?;
    Some(i32::from_le_bytes(out[..4].try_into().unwrap()))
}

fn asus_read(h: HANDLE, device: u32) -> Option<i32> { Some(asus(h, ASUS_GET, device, 0)? - 65536) }

fn asus_cpu_temp(h: HANDLE) -> Option<i32> {
    asus_read(h, 0x0012_0094).filter(|c| (1..=125).contains(c))
}

fn disk_temp(h: HANDLE) -> Option<i32> {
    let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceTemperatureProperty, QueryType: PropertyStandardQuery, ..Default::default() };
    let input = unsafe { std::slice::from_raw_parts(&q as *const _ as *const u8, size_of::<STORAGE_PROPERTY_QUERY>()) };
    let mut out = [0u8; 512];
    let n = control(h, IOCTL_STORAGE_QUERY_PROPERTY, input, &mut out)?;
    if n < size_of::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>() {
        return None;
    }
    let d: STORAGE_TEMPERATURE_DATA_DESCRIPTOR = unsafe { std::ptr::read_unaligned(out.as_ptr() as *const _) };
    let c = d.TemperatureInfo[0].Temperature as i32;
    (d.InfoCount > 0 && (1..=125).contains(&c)).then_some(c)
}

/// This program's own private memory, in bytes.
fn own_memory() -> usize {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
    }
    m.PrivateUsage.max(m.PagefileUsage)
}
