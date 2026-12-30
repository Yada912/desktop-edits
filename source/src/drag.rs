//! Dragging in and out, and the clipboard. Both carry the same two kinds of data:
//! a list of files, or text. Files are only ever offered as "copy" or "link".
use crate::store::Thing;
use std::cell::Cell;
use std::mem::{size_of, ManuallyDrop};
use windows::core::{implement, Error, Ref, Result, BOOL, HRESULT};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{DragQueryFileW, SHCreateStdEnumFmtEtc, DROPFILES, HDROP};

const FILES: u16 = CF_HDROP.0;
const TEXT: u16 = CF_UNICODETEXT.0;

fn format(cf: u16) -> FORMATETC {
    FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

/// What a copy or drag of these things carries. Text is always there, so a file's
/// path can be pasted into a text box too.
fn pack(things: &[Thing]) -> Vec<(u16, Vec<u8>)> {
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let mut out = Vec::new();
    let files: String = things.iter().filter_map(|t| match t { Thing::File(p) => Some(format!("{p}\0")), _ => None }).collect();
    if !files.is_empty() {
        let mut b = (size_of::<DROPFILES>() as u32).to_le_bytes().to_vec();
        b.resize(size_of::<DROPFILES>(), 0);
        b[16] = 1; // the paths are Unicode
        b.extend(wide(&files));
        b.extend([0, 0]);
        out.push((FILES, b));
    }
    let text = things.iter().map(|t| t.value()).collect::<Vec<_>>().join("\r\n");
    out.push((TEXT, wide(&format!("{text}\0"))));
    out
}

fn global(bytes: &[u8]) -> Result<HGLOBAL> {
    unsafe {
        let m = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(m) as *mut u8;
        if p.is_null() {
            let e = Error::from_thread();
            let _ = GlobalFree(Some(m));
            return Err(e);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(m);
        Ok(m)
    }
}

pub fn copy(hwnd: HWND, things: &[Thing]) -> Result<()> {
    unsafe {
        OpenClipboard(Some(hwnd))?;
        let put = (|| {
            EmptyClipboard()?;
            for (cf, bytes) in pack(things) {
                let m = global(&bytes)?;
                // Once this succeeds, Windows owns the memory.
                if let Err(e) = SetClipboardData(cf as u32, Some(HANDLE(m.0))) {
                    let _ = GlobalFree(Some(m));
                    return Err(e);
                }
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        put
    }
}

pub fn unpack(data: &IDataObject) -> Vec<Thing> {
    let get = |cf| unsafe { data.GetData(&format(cf)) }.ok().filter(|m| m.tymed == TYMED_HGLOBAL.0 as u32);
    if let Some(mut m) = get(FILES) {
        let mut out = Vec::new();
        unsafe {
            let h = HDROP(m.u.hGlobal.0);
            for i in 0..DragQueryFileW(h, u32::MAX, None) {
                let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
                out.push(Thing::File(String::from_utf16_lossy(&b[..n])));
            }
            ReleaseStgMedium(&mut m);
        }
        return out;
    }
    if let Some(mut m) = get(TEXT) {
        unsafe {
            let (p, max) = (GlobalLock(m.u.hGlobal) as *const u16, GlobalSize(m.u.hGlobal) / 2);
            let text = if p.is_null() { String::new() } else {
                let all = std::slice::from_raw_parts(p, max);
                String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(max)])
            };
            let _ = GlobalUnlock(m.u.hGlobal);
            ReleaseStgMedium(&mut m);
            return vec![Thing::Text(text)];
        }
    }
    Vec::new()
}

/// What a window wants to know while something is dragged over it.
pub trait Drops: 'static {
    /// The pointer, in screen pixels. Returns whether a drop here would be taken.
    fn over(&self, x: i32, y: i32) -> bool;
    fn leave(&self);
    fn take(&self, things: Vec<Thing>);
}

#[implement(IDropTarget)]
struct Target { to: Box<dyn Drops>, usable: Cell<bool> }

impl Target_Impl {
    fn answer(&self, pt: &POINTL, effect: *mut DROPEFFECT) {
        // Always asks: the window must hear about every move so it can close the Shelf again.
        let yes = self.to.over(pt.x, pt.y) && self.usable.get();
        unsafe {
            *effect = if !yes { DROPEFFECT_NONE } else if (*effect).contains(DROPEFFECT_LINK) { DROPEFFECT_LINK } else { *effect & DROPEFFECT_COPY };
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let has = |cf| data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&format(cf)) } == S_OK);
        self.usable.set(has(FILES) || has(TEXT));
        self.answer(pt, effect);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(pt, effect);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.to.leave();
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(pt, effect);
        let taken = unsafe { *effect } != DROPEFFECT_NONE;
        self.to.leave();
        if let (true, Some(d)) = (taken, data.as_ref()) {
            self.to.take(unpack(d));
        }
        Ok(())
    }
}

pub fn accept(hwnd: HWND, to: impl Drops) -> Result<()> {
    let t: IDropTarget = Target { to: Box::new(to), usable: Cell::new(false) }.into();
    unsafe { RegisterDragDrop(hwnd, &t) }
}

#[implement(IDataObject)]
struct Data(Vec<(u16, Vec<u8>)>);

impl Data_Impl {
    fn find(&self, f: *const FORMATETC) -> Option<&[u8]> {
        let f = unsafe { f.as_ref()? };
        if f.tymed & TYMED_HGLOBAL.0 as u32 == 0 || f.dwAspect != DVASPECT_CONTENT.0 {
            return None;
        }
        self.0.iter().find(|d| d.0 == f.cfFormat).map(|d| d.1.as_slice())
    }
}

impl IDataObject_Impl for Data_Impl {
    fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
        let bytes = self.find(f).ok_or(Error::from(DV_E_FORMATETC))?;
        Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: global(bytes)? }, pUnkForRelease: ManuallyDrop::new(None) })
    }
    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT { if self.find(f).is_some() { S_OK } else { DV_E_FORMATETC } }
    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        if let Some(o) = unsafe { out.as_mut() } { o.ptd = std::ptr::null_mut() }
        E_NOTIMPL
    }
    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        if direction != DATADIR_GET.0 as u32 { return Err(E_NOTIMPL.into()) }
        unsafe { SHCreateStdEnumFmtEtc(&self.0.iter().map(|d| format(d.0)).collect::<Vec<_>>()) }
    }
    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
}

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() { DRAGDROP_S_CANCEL } else if !keys.contains(MK_LBUTTON) { DRAGDROP_S_DROP } else { S_OK }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT { DRAGDROP_S_USEDEFAULTCURSORS }
}

/// Drags these things to another program. Returns when the drag ends.
pub fn send(things: &[Thing]) {
    let data: IDataObject = Data(pack(things)).into();
    let source: IDropSource = Source.into();
    let mut effect = DROPEFFECT_NONE;
    unsafe { let _ = DoDragDrop(&data, &source, DROPEFFECT_COPY | DROPEFFECT_LINK, &mut effect); }
}
