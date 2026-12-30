//! What only the pages show: apps using the most, battery health, extra temperatures.
//! Read while a page is open and dropped when it closes.
use crate::config::Id;
use crate::read::{control, open, Reader};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::GetTickCount64;

pub struct Program { pub name: String, pub count: u32, pub memory: u64, pub cpu: f32, time: u64 }

#[derive(Default)]
pub struct Battery { pub health: Option<u32>, pub cycles: u32, pub temp: Option<i32>, pub milliwatts: Option<i32> }

#[derive(Default)]
pub struct Detail {
    pub programs: Vec<Program>,
    pub processes: u32,
    pub battery: Battery,
    /// Windows' own temperature zones: name and °C.
    pub zones: Vec<(String, i32)>,
    pub gpu_name: Option<String>,
    pub gpu_memory: u64,
    pub free: Option<(u64, u64)>,
    pub fan: Option<i32>,
    times: HashMap<String, u64>,
    at: u64,
}

impl Detail {
    pub fn read(&mut self, page: Id, r: &Reader) {
        match page {
            Id::Cpu => { self.programs(); self.fan = r.fan(); }
            Id::Ram => self.programs(),
            Id::Gpu => {
                if self.gpu_name.is_none() { self.gpu_name = crate::gpu::name() }
                self.gpu_memory = r.gpu_memory();
            }
            Id::Ssd => {
                let (mut free, mut all) = (0, 0);
                self.free = unsafe { GetDiskFreeSpaceExW(w!("C:\\"), None, Some(&mut all), Some(&mut free)) }.is_ok().then_some((free, all));
            }
            Id::Battery => self.battery = battery().unwrap_or_default(),
            Id::Temps => { self.zones = zones(); self.battery = battery().unwrap_or_default(); }
            _ => {}
        }
        if cfg!(feature = "sample") {
            self.zones = vec![("TZ00".into(), 52)];
            self.battery = Battery { health: Some(91), cycles: 214, temp: None, milliwatts: Some(-8200) };
            self.gpu_name = Some("Sample graphics".into());
            (self.gpu_memory, self.fan) = (1_180_000_000, Some(2400));
        }
    }

    /// One call lists every program with its memory and CPU time, without opening any of them.
    fn programs(&mut self) {
        let mut size = 512 * 1024;
        // u64s, so that every number inside starts on a proper boundary.
        let buffer: Vec<u64> = loop {
            let mut b = vec![0u64; size / 8];
            let mut need = 0;
            let s = unsafe { NtQuerySystemInformation(SystemProcessInformation, b.as_mut_ptr() as *mut c_void, size as u32, &mut need) };
            if s.is_ok() { break b }
            if s != STATUS_INFO_LENGTH_MISMATCH || size > 32 << 20 { return }
            size = (need as usize + 64 * 1024).max(size * 2);
        };
        let start = buffer.as_ptr() as *const u8;
        let bytes = buffer.len() * 8;
        let mut all: HashMap<String, Program> = HashMap::new();
        let (mut at, mut count) = (0, 0);
        // Offsets in the 64-bit SYSTEM_PROCESS_INFORMATION record. Windows' own headers leave some unnamed.
        const PRIVATE: usize = 8;
        const USER: usize = 40;
        const KERNEL: usize = 48;
        const NAME_BYTES: usize = 56;
        const NAME: usize = 64;
        const PID: usize = 80;
        const WORKING_SET: usize = 144;
        while at + WORKING_SET + 8 <= bytes {
            let word = |o: usize| unsafe { (start.add(at + o) as *const u64).read_unaligned() };
            let next = word(0) as u32 as usize;
            if word(PID) != 0 { // number 0 is idle time, not a program
                count += 1;
                let (len, from) = ((word(NAME_BYTES) as u16) as usize / 2, word(NAME) as usize);
                let inside = from >= start as usize && from + len * 2 <= start as usize + bytes;
                let name = if len > 0 && inside { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(from as *const u16, len) }) } else { "System".into() };
                let name = name.strip_suffix(".exe").or(name.strip_suffix(".EXE")).unwrap_or(&name).to_string();
                let memory = match word(PRIVATE) { 0 => word(WORKING_SET), m => m };
                let p = all.entry(name.clone()).or_insert(Program { name, count: 0, memory: 0, cpu: 0.0, time: 0 });
                p.count += 1;
                p.memory += memory;
                p.time += word(USER) + word(KERNEL);
            }
            if next == 0 { break }
            at += next;
        }
        let now = unsafe { GetTickCount64() };
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let whole = (now - self.at) as f32 * 10_000.0 * cores;
        for p in all.values_mut() {
            if let (true, Some(t)) = (self.at > 0 && whole > 0.0, self.times.get(&p.name)) { p.cpu = p.time.saturating_sub(*t) as f32 * 100.0 / whole }
        }
        self.times = all.values().map(|p| (p.name.clone(), p.time)).collect();
        (self.at, self.processes) = (now, count);
        self.programs = all.into_values().collect();
    }

    pub fn most_memory(&self) -> Vec<&Program> {
        let mut v: Vec<&Program> = self.programs.iter().collect();
        v.sort_by_key(|p| std::cmp::Reverse(p.memory));
        v.truncate(5);
        v
    }
    pub fn most_cpu(&self) -> Vec<&Program> {
        let mut v: Vec<&Program> = self.programs.iter().filter(|p| p.cpu >= 0.05).collect();
        v.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        v.truncate(5);
        v
    }
}

/// Tenths of a degree above absolute zero, as Windows reports them, to °C.
fn celsius(tenths: f64) -> Option<i32> {
    let c = (tenths / 10.0 - 273.15).round() as i32;
    (1..=125).contains(&c).then_some(c)
}

fn battery() -> Option<Battery> {
    unsafe {
        let mut len = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVICE_BATTERY, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len < 2 { return None }
        let mut path = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DEVICE_BATTERY, None, &mut path, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS { return None }
        // The list ends with an empty name, so its start is always one complete path.
        let h = open(PCWSTR(path.as_ptr()), GENERIC_READ.0 | GENERIC_WRITE.0)?;
        let found = (|| {
            let mut four = [0u8; 4];
            control(h, IOCTL_BATTERY_QUERY_TAG, &0u32.to_le_bytes(), &mut four)?;
            let tag = u32::from_le_bytes(four);
            let ask = |level: i32, out: &mut [u8]| control(h, IOCTL_BATTERY_QUERY_INFORMATION, &[tag.to_le_bytes(), level.to_le_bytes(), [0; 4]].concat(), out);
            let mut b = Battery::default();
            let mut raw = [0u8; size_of::<BATTERY_INFORMATION>()];
            if ask(0, &mut raw).is_some_and(|n| n == raw.len()) {
                let i: BATTERY_INFORMATION = std::ptr::read_unaligned(raw.as_ptr() as *const _);
                if i.DesignedCapacity > 0 && i.FullChargedCapacity > 0 && i.DesignedCapacity != u32::MAX && i.FullChargedCapacity != u32::MAX {
                    b.health = Some((i.FullChargedCapacity as u64 * 100 / i.DesignedCapacity as u64).min(100) as u32);
                }
                b.cycles = i.CycleCount;
            }
            if ask(2, &mut four).is_some() { b.temp = celsius(u32::from_le_bytes(four) as f64) }
            // Power state, capacity, voltage, rate: only the rate is used. The question asks for an answer at once.
            let mut status = [0u8; 16];
            let wait = [tag, 0, 0, 0, 0].map(u32::to_le_bytes).concat();
            if control(h, IOCTL_BATTERY_QUERY_STATUS, &wait, &mut status).is_some() {
                b.milliwatts = Some(i32::from_le_bytes(status[12..].try_into().ok()?)).filter(|r| *r != i32::MIN);
            }
            Some(b)
        })();
        let _ = CloseHandle(h);
        found
    }
}

/// The performance library is opened only for this one reading, and closed again.
fn zones() -> Vec<(String, i32)> {
    let mut out = Vec::new();
    unsafe {
        let (mut q, mut c) = Default::default();
        if PdhOpenQueryW(None, 0, &mut q) != 0 { return out }
        if PdhAddEnglishCounterW(q, w!(r"\Thermal Zone Information(*)\High Precision Temperature"), 0, &mut c) == 0 && PdhCollectQueryData(q) == 0 {
            let (mut size, mut n) = (0, 0);
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None);
            let mut b = vec![0u64; size as usize / 8 + 1];
            if size > 0 && PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(b.as_mut_ptr() as *mut _)) == 0 {
                for i in std::slice::from_raw_parts(b.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, n as usize) {
                    let name = i.szName.to_string().unwrap_or_default();
                    if let Some(t) = celsius(i.FmtValue.Anonymous.doubleValue) { out.push((name.rsplit('.').next().unwrap_or("").to_string(), t)) }
                }
            }
        }
        PdhCloseQuery(q);
    }
    out
}
