use std::cell::RefCell;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

struct MutedOutput {
    volume: IAudioEndpointVolume,
    previous: bool,
    _apartment: crate::com::Apartment,
}

impl Drop for MutedOutput {
    fn drop(&mut self) {
        // Restore this endpoint even if the default device changed.
        let _ = unsafe { self.volume.SetMute(self.previous, std::ptr::null()) };
    }
}

thread_local! {
    static MUTED: RefCell<Option<MutedOutput>> = const { RefCell::new(None) };
}

pub fn mute(on: bool) {
    MUTED.with(|muted| {
        let mut muted = muted.borrow_mut();
        if !on {
            muted.take();
        } else if muted.is_none() {
            let Some(apartment) = crate::com::Apartment::new() else { return };
            let result: windows::core::Result<MutedOutput> = unsafe {
                (|| {
                    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
                    let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
                    let previous = volume.GetMute()?.as_bool();
                    volume.SetMute(true, std::ptr::null())?;
                    Ok(MutedOutput {
                        volume,
                        previous,
                        _apartment: apartment,
                    })
                })()
            };
            *muted = result.ok();
        }
    });
}
