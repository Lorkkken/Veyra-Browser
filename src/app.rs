use windows::{
    Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize},
    core::Result,
};

use crate::{navigation, window};

pub fn run() -> Result<()> {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    // Establish the process scale before WinRT or WebView2 creates any HWND.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    let _apartment = Apartment::init()?;
    let url = navigation::startup_url(std::env::args_os().nth(1))?;
    window::run(url)
}

// WebView2 and Windows.Foundation.Uri share the UI thread's STA.
pub(crate) struct Apartment(std::marker::PhantomData<*mut ()>);

impl Apartment {
    pub fn init() -> Result<Self> {
        // windows-rs caches WinRT factories across test threads. Keep COM alive for
        // the test process even when the last individual test STA shuts down.
        #[cfg(test)]
        {
            static RUNTIME: std::sync::Once = std::sync::Once::new();
            RUNTIME.call_once(|| unsafe {
                let _cookie =
                    windows::Win32::System::Com::CoIncrementMTAUsage().expect("test COM lifetime");
            });
        }
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
        Ok(Self(std::marker::PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // The guard cannot move to another thread. All windows have closed.
        unsafe { RoUninitialize() };
    }
}
