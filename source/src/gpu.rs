//! Graphics use, read from the same Windows graphics counters Task Manager uses.
use std::ffi::c_void;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP};

struct Adapter { handle: u32, luid: LUID, nodes: Vec<i64>, segments: u32 }

pub struct Gpu { adapters: Vec<Adapter>, at: u64 }

fn stats(luid: LUID, kind: D3DKMT_QUERYSTATISTICS_TYPE, which: u32) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
    let mut q = D3DKMT_QUERYSTATISTICS { Type: kind, AdapterLuid: luid, ..Default::default() };
    // The number of the engine or memory segment sits at the same place for both kinds of question.
    q.Anonymous.QueryNode.NodeId = which;
    // Windows writes the answer into the same block it was asked with.
    unsafe { D3DKMTQueryStatistics(&raw mut q) }.is_ok().then_some(q.QueryResult)
}

fn ask<T: Default>(adapter: u32, kind: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
    let mut v = T::default();
    let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: adapter, Type: kind, pPrivateDriverData: &mut v as *mut T as *mut c_void, PrivateDriverDataSize: size_of::<T>() as u32 };
    unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok().then_some(v)
}

impl Gpu {
    /// Opens the graphics chip behind each connected screen.
    pub fn open() -> Option<Gpu> {
        const SOFTWARE: u32 = 1 << 2;
        let mut g = Gpu { adapters: Vec::new(), at: 0 };
        for d in screens() {
            let mut o = D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME { DeviceName: d.DeviceName, ..Default::default() };
            if !unsafe { D3DKMTOpenAdapterFromGdiDisplayName(&mut o) }.is_ok() { continue }
            // Made at once, so that leaving this round for any reason closes the handle.
            let mut a = Adapter { handle: o.hAdapter, luid: o.AdapterLuid, nodes: Vec::new(), segments: 0 };
            if g.adapters.iter().any(|b| b.luid == a.luid) || ask::<u32>(a.handle, KMTQAITYPE_ADAPTERTYPE).is_none_or(|t| t & SOFTWARE != 0) { continue }
            let Some(r) = stats(a.luid, D3DKMT_QUERYSTATISTICS_ADAPTER, 0) else { continue };
            let i = unsafe { r.AdapterInformation };
            if !(1..=64).contains(&i.NodeCount) { continue }
            (a.nodes, a.segments) = (vec![0; i.NodeCount as usize], i.NbSegments.min(32));
            g.adapters.push(a);
        }
        (!g.adapters.is_empty()).then_some(g)
    }

    /// Use of the busiest engine since the last call, in percent; `now` is in milliseconds.
    /// None when the driver has gone, for example after an update, so the caller can open it again.
    pub fn busy(&mut self, now: u64) -> Option<Option<u32>> {
        let passed = (now - self.at) as i64 * 10_000;
        let first = self.at == 0 || passed == 0;
        let mut most = 0;
        for a in &mut self.adapters {
            for (n, last) in a.nodes.iter_mut().enumerate() {
                let ran = unsafe { stats(a.luid, D3DKMT_QUERYSTATISTICS_NODE, n as u32)?.NodeInformation.GlobalInformation.RunningTime };
                if !first { most = most.max((ran - *last) * 100 / passed) }
                *last = ran;
            }
        }
        self.at = now;
        Some((!first).then_some(most.clamp(0, 100) as u32))
    }

    pub fn temp(&self) -> Option<i32> {
        self.adapters.iter().filter_map(|a| {
            let c = ask::<D3DKMT_ADAPTER_PERFDATA>(a.handle, KMTQAITYPE_ADAPTERPERFDATA)?.Temperature as i32 / 10;
            (1..=125).contains(&c).then_some(c)
        }).max()
    }

    pub fn memory(&self) -> u64 {
        self.adapters.iter().flat_map(|a| (0..a.segments).filter_map(|n| Some(unsafe { stats(a.luid, D3DKMT_QUERYSTATISTICS_SEGMENT, n)?.SegmentInformation.BytesResident }))).sum()
    }
}

impl Drop for Adapter {
    fn drop(&mut self) { unsafe { let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.handle }); } }
}

/// The connected screens, as Windows names them.
fn screens() -> impl Iterator<Item = DISPLAY_DEVICEW> {
    (0..).map_while(|n| {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        unsafe { EnumDisplayDevicesW(None, n, &mut d, 0) }.as_bool().then_some(d)
    }).filter(|d| d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP))
}

pub fn name() -> Option<String> {
    let d = screens().next()?;
    let n = d.DeviceString.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&d.DeviceString[..n]))
}
