use super::Engine;
use std::{cell::Cell, rc::Rc};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, DocumentTitleChangedEventHandler,
    FaviconChangedEventHandler, GetFaviconCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, take_pwstr,
};
use windows::{
    Win32::{Graphics::Imaging::*, System::Com::*},
    core::{Interface, PWSTR, Result},
};

pub const ICON_SIZE: u32 = 16;
pub const ICON_BYTES: usize = (ICON_SIZE * ICON_SIZE * 4) as usize;
pub fn brand_icon() -> Result<Vec<u8>> {
    let bytes = include_bytes!("../../assets/icons/veyra-16.png");
    // The resource has static lifetime and the stream is consumed on this STA.
    let stream = unsafe { windows::Win32::UI::Shell::SHCreateMemStream(Some(bytes)) }
        .ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
    decode(stream)
}
fn decode(stream: IStream) -> Result<Vec<u8>> {
    // Decode the PNG supplied by the runtime, without fetching a site URL.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?
            .GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if width > 512 || height > 512 {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame)?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(
            &source,
            ICON_SIZE,
            ICON_SIZE,
            WICBitmapInterpolationModeFant,
        )?;
        let mut pixels = vec![0; ICON_BYTES];
        scaler.CopyPixels(std::ptr::null(), ICON_SIZE * 4, &mut pixels)?;
        Ok(pixels)
    }
}

impl Engine {
    pub fn events(
        &self,
        title: impl Fn(String) + 'static,
        icon: impl Fn(Option<Vec<u8>>) + 'static,
        shortcut: impl Fn(u32) -> bool + 'static,
    ) -> Result<()> {
        self.accelerators(shortcut)?;
        unsafe {
            let mut token = 0;
            self.view.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |view, _| {
                    if let Some(view) = view {
                        let mut text = PWSTR::null();
                        view.DocumentTitle(&mut text)?;
                        title(take_pwstr(text));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            if let Ok(view) = self.view.cast::<ICoreWebView2_15>() {
                let revision = Rc::new(Cell::new(0u64));
                let icon = Rc::new(icon);
                let fetch = Rc::new(move |sender: ICoreWebView2| -> Result<()> {
                    let source = super::start_page::source_url(&sender)?;
                    let current = revision.get().wrapping_add(1);
                    revision.set(current);
                    let revision = revision.clone();
                    let icon = icon.clone();
                    sender.cast::<ICoreWebView2_15>()?.GetFavicon(
                        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                        &GetFaviconCompletedHandler::create(Box::new(move |status, stream| {
                            if status.is_ok()
                                && revision.get() == current
                                && super::start_page::source_url(&sender)
                                    .is_ok_and(|url| url == source)
                                && let Some(data) = stream.and_then(|s| decode(s).ok())
                            {
                                icon(Some(data));
                            }
                            Ok(())
                        })),
                    )
                });
                let changed = fetch.clone();
                view.add_FaviconChanged(
                    &FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            changed(sender)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                // Cached navigations do not necessarily raise FaviconChanged.
                self.view.add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        let mut success = windows::core::BOOL::default();
                        if let (Some(sender), Some(args)) = (sender, args) {
                            args.IsSuccess(&mut success)?;
                            if success.as_bool() {
                                fetch(sender)?;
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }
            Ok(())
        }
    }
}

impl Engine {
    pub fn accelerators(&self, shortcut: impl Fn(u32) -> bool + 'static) -> Result<()> {
        unsafe {
            self.controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        args.KeyEventKind(&mut kind)?;
                        let mut key = 0;
                        args.VirtualKey(&mut key)?;
                        if matches!(
                            kind,
                            COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                                | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        ) && shortcut(key)
                        {
                            args.SetHandled(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut 0,
            )
        }
    }
}
