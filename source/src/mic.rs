//! Default microphone: mute state, and a notice from Windows when it changes.
use windows::core::{implement, Result};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[implement(IAudioEndpointVolumeCallback)]
struct Watch {
    hwnd: isize,
    msg: u32,
}

impl IAudioEndpointVolumeCallback_Impl for Watch_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), self.msg, WPARAM(0), LPARAM(0)) }
    }
}

pub struct Mic {
    volume: IAudioEndpointVolume,
    _watch: IAudioEndpointVolumeCallback,
}

impl Mic {
    /// `msg` is posted to `hwnd` whenever the mute state may have changed.
    pub fn open(hwnd: HWND, msg: u32) -> Result<Mic> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let volume: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None)?;
            let watch: IAudioEndpointVolumeCallback = Watch { hwnd: hwnd.0 as isize, msg }.into();
            volume.RegisterControlChangeNotify(&watch)?;
            Ok(Mic { volume, _watch: watch })
        }
    }
    pub fn muted(&self) -> bool {
        unsafe { self.volume.GetMute() }.is_ok_and(|m| m.as_bool())
    }
    pub fn toggle(&self) -> bool {
        unsafe { self.volume.SetMute(!self.muted(), std::ptr::null()) }.is_ok()
    }
}
