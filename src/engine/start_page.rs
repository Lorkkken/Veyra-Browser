use super::Engine;
use crate::settings;
use crate::{downloads, navigation, new_tab};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::*, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::{
    Win32::{Foundation::E_OUTOFMEMORY, UI::Shell::SHCreateMemStream},
    core::{HSTRING, Interface, PWSTR, Result, w},
};

const HEADERS: &str = concat!(
    "Content-Type: text/html; charset=utf-8\r\n",
    "Cache-Control: no-store\r\n",
    "X-Content-Type-Options: nosniff\r\n",
    "X-DNS-Prefetch-Control: off\r\n",
    "Referrer-Policy: no-referrer\r\n",
    "Content-Security-Policy: default-src 'none'; img-src 'self'; script-src 'unsafe-inline'; ",
    "style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"
);

fn logo(url: &str) -> Option<&'static [u8]> {
    let path = [new_tab::URL, settings::GENERAL, downloads::URL]
        .iter()
        .find_map(|origin| url.strip_prefix(origin))?;
    match path {
        "veyra-32.png" => Some(include_bytes!("../../assets/icons/veyra-32.png")),
        "veyra-128.png" => Some(include_bytes!("../../assets/icons/veyra-128.png")),
        _ => None,
    }
}

pub(super) fn source_url(view: &ICoreWebView2) -> Result<String> {
    let mut source = PWSTR::null();
    unsafe { view.Source(&mut source)? };
    Ok(take_pwstr(source))
}

impl Engine {
    pub fn install_internal_pages(
        &self,
        dark: fn() -> bool,
        control: impl Fn(&str) + 'static,
        download_command: impl Fn(&str, bool) + 'static,
    ) -> Result<()> {
        // Serve the reserved origin in memory without exposing host objects.
        unsafe {
            let env = self.view.cast::<ICoreWebView2_2>()?.Environment()?;
            let mut token = 0;
            self.view.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let request = args.Request()?;
                    let (mut uri, mut method) = (PWSTR::null(), PWSTR::null());
                    request.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    request.Method(&mut method)?;
                    let method = take_pwstr(method);
                    // Only the three reserved, intercepted origins can request these assets.
                    if method=="GET" && let Some(png)=logo(&uri) {
                        let stream=SHCreateMemStream(Some(png)).ok_or(E_OUTOFMEMORY)?;
                        return args.SetResponse(&env.CreateWebResourceResponse(&stream,200,w!("OK"),w!("Content-Type: image/png\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff"))?);
                    }
                    let (status, reason, body) = match (method.as_str(), uri.as_str()) {
                        ("GET", url) if settings::internal(url) => (
                            200,
                            w!("OK"),
                            new_tab::themed_html(include_str!("../settings.html"), dark()),
                        ),
                        ("GET", new_tab::URL) => (200, w!("OK"), new_tab::html(dark())),
                        ("GET", downloads::URL | downloads::PANEL) => (
                            200,
                            w!("OK"),
                            downloads::html(dark(), uri == downloads::PANEL),
                        ),
                        _ => (404, w!("Not Found"), String::new()),
                    };
                    let stream = SHCreateMemStream(Some(body.as_bytes())).ok_or(E_OUTOFMEMORY)?;
                    args.SetResponse(&env.CreateWebResourceResponse(
                        &stream,
                        status,
                        reason,
                        &HSTRING::from(HEADERS),
                    )?)
                })),
                &mut token,
            )?;
            for filter in [
                new_tab::ORIGIN_FILTER,
                downloads::FILTER,
                "https://settings.veyra.invalid/*",
            ] {
                let filter = &HSTRING::from(filter);
                if let Ok(view) = self.view.cast::<ICoreWebView2_22>() {
                    view.AddWebResourceRequestedFilterWithRequestSourceKinds(
                        filter,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                    )?;
                } else {
                    self.view.AddWebResourceRequestedFilter(
                        filter,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    )?;
                }
            }

            self.view.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |view, args| {
                    let (Some(view), Some(args)) = (view, args) else {
                        return Ok(());
                    };
                    let mut source = PWSTR::null();
                    args.Source(&mut source)?;
                    let source = take_pwstr(source);
                    if (source != new_tab::URL
                        && !settings::internal(&source)
                        && !downloads::is_page(&source))
                        || source != source_url(&view)?
                    {
                        return Ok(());
                    }
                    let mut message = PWSTR::null();
                    if args.TryGetWebMessageAsString(&mut message).is_err() {
                        return Ok(());
                    }
                    let message = take_pwstr(message);
                    if settings::internal(&source) {
                        if message.len() < 65536 {
                            control(&message)
                        }
                    } else if downloads::is_page(&source) {
                        download_command(&message, source == downloads::PANEL);
                    } else if message == "ready" {
                        view.PostWebMessageAsString(&HSTRING::from(new_tab::scheme(dark())))?;
                    } else if let Some(input) = message
                        .strip_prefix("search:")
                        .filter(|input| input.len() <= 16_384)
                    {
                        if let Some(url) = navigation::resolve(input) {
                            view.Navigate(&HSTRING::from(url))?;
                        } else {
                            view.PostWebMessageAsString(w!("invalid"))?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
        }
    }

    pub fn publish_downloads(&self, payload: impl FnOnce(bool) -> serde_json::Value) -> Result<()> {
        let source = source_url(&self.view)?;
        if downloads::is_page(&source) {
            let json = payload(source == downloads::PANEL);
            unsafe {
                self.view
                    .PostWebMessageAsJson(&HSTRING::from(json.to_string()))?;
            }
        }
        Ok(())
    }

    pub fn restrict_panel(&self) -> Result<()> {
        use webview2_com::NavigationStartingEventHandler;
        unsafe {
            self.view
                .Settings()?
                .SetAreDefaultContextMenusEnabled(false)?;
            self.view.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        if take_pwstr(uri) != downloads::PANEL {
                            args.SetCancel(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut 0,
            )
        }
    }

    pub fn update_start_page_theme(&self, dark: bool) -> Result<()> {
        if source_url(&self.view)? == new_tab::URL {
            unsafe {
                self.view
                    .PostWebMessageAsString(&HSTRING::from(new_tab::scheme(dark)))?
            };
        }
        Ok(())
    }
}
