use std::{cell::Cell, path::PathBuf};

use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, HistoryChangedEventHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, SourceChangedEventHandler,
    take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, E_POINTER, ERROR_FILE_NOT_FOUND, HWND, RECT},
        UI::WindowsAndMessaging::IsWindow,
    },
    core::{BOOL, Error, HSTRING, Interface, PCWSTR, PWSTR, Result},
};

use crate::navigation::{self, Command};

pub struct Engine {
    controller: ICoreWebView2Controller,
    view: ICoreWebView2,
    visible: Cell<Option<bool>>,
}

#[derive(Clone)]
pub struct Environment(ICoreWebView2Environment);
fn color(rgb: u32) -> COREWEBVIEW2_COLOR {
    let [_, r, g, b] = rgb.to_be_bytes();
    COREWEBVIEW2_COLOR {
        A: 255,
        R: r,
        G: g,
        B: b,
    }
}
impl Environment {
    pub fn version(&self) -> Result<String> {
        let mut value = PWSTR::null();
        // BrowserVersionString returns a COM-owned allocation on success.
        unsafe {
            self.0.BrowserVersionString(&mut value)?;
        }
        Ok(take_pwstr(value))
    }
    pub fn start(
        hwnd: HWND,
        ready: impl FnOnce(Self) -> Result<()> + 'static,
        fail: fn(Error),
    ) -> Result<()> {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| Error::new(E_FAIL, "Cannot locate Local AppData."))?;
        // Keep existing Alpha profiles in place. Never copy or replace a live WebView profile.
        let legacy = local.join("Veyra Browser Alpha/WebView2");
        let current = local.join("Veyra Browser/WebView2");
        let profile = if !current.exists() && legacy.is_dir() {
            legacy
        } else {
            current
        };
        let profile = HSTRING::from(profile.as_os_str());
        let options = CoreWebView2EnvironmentOptions::default();
        // Keep crash reports local. Options are still exclusively owned here.
        unsafe {
            options.set_are_browser_extensions_enabled(true);
            options.set_is_custom_crash_reporting_enabled(true)
        };
        let options: ICoreWebView2EnvironmentOptions = options.into();

        // Both callbacks run on the window's STA. It can close at either step.
        unsafe {
            let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |status, environment| {
                    if !IsWindow(Some(hwnd)).as_bool() {
                        return Ok(());
                    }
                    let result = status.and_then(|_| {
                        let env = environment.ok_or_else(|| Error::from_hresult(E_POINTER))?;
                        ready(Self(env))
                    });
                    if let Err(error) = result {
                        fail(error);
                    }
                    Ok(())
                },
            ));
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &profile, &options, &handler)
                .map_err(|error| {
                    if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() {
                        Error::new(
                            error.code(),
                            "Microsoft Edge WebView2 Runtime was not found.",
                        )
                    } else {
                        error
                    }
                })
        }
    }

    pub fn create(
        &self,
        hwnd: HWND,
        background: u32,
        done: impl FnOnce(Result<Engine>) + 'static,
    ) -> Result<()> {
        unsafe {
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |status, controller| {
                    let result = status.and_then(|_| Engine::new(controller, background));
                    if IsWindow(Some(hwnd)).as_bool() {
                        done(result);
                    }
                    Ok(())
                },
            ));
            if let Ok(env) = self.0.cast::<ICoreWebView2Environment10>() {
                let options = env.CreateCoreWebView2ControllerOptions()?;
                if let Ok(opts) = options.cast::<ICoreWebView2ControllerOptions3>() {
                    opts.SetDefaultBackgroundColor(color(background))?;
                    return env.CreateCoreWebView2ControllerWithOptions(hwnd, &options, &handler);
                }
            }
            self.0.CreateCoreWebView2Controller(hwnd, &handler)
        }
    }
}

#[cfg(test)]
mod settings_test;

pub mod download;
mod events;
pub use events::{ICON_BYTES, ICON_SIZE, brand_icon};
mod profile;
mod start_page;
impl Engine {
    fn new(controller: Option<ICoreWebView2Controller>, background: u32) -> Result<Self> {
        let controller = controller.ok_or_else(|| Error::from_hresult(E_POINTER))?;
        let view = unsafe {
            controller.SetIsVisible(false)?;
            controller
                .cast::<ICoreWebView2Controller2>()?
                .SetDefaultBackgroundColor(color(background))?;
            let view = controller.CoreWebView2()?;
            // No page needs native host objects. Keep the narrowly scoped message bridge only.
            view.Settings()?.SetAreHostObjectsAllowed(false)?;
            view
        };
        Ok(Self {
            controller,
            view,
            visible: Cell::new(None),
        })
    }

    pub fn restrict_navigation(
        &self,
        initial: &str,
        open: impl Fn(String) + 'static,
    ) -> Result<()> {
        // Only allow the initial local HTML navigation explicitly selected by the OS.
        let local =
            std::cell::Cell::new(initial.starts_with("file:///").then(|| initial.to_string()));
        // WebView2 owns handlers until Close. They never retain the controller.
        unsafe {
            let mut token = 0;
            self.view.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    let args = args.ok_or_else(|| Error::from_hresult(E_POINTER))?;
                    let mut uri = PWSTR::null();
                    let initial = local.take();
                    let ok = args.Uri(&mut uri).is_ok();
                    let target = take_pwstr(uri);
                    if !ok
                        || (!navigation::is_web_url(&target) && initial.as_ref() != Some(&target))
                    {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.view.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    let args = args.ok_or_else(|| Error::from_hresult(E_POINTER))?;
                    args.SetHandled(true)?;
                    let mut user = BOOL::default();
                    args.IsUserInitiated(&mut user)?;
                    if user.as_bool() {
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        let url = take_pwstr(uri);
                        if navigation::is_web_url(&url) {
                            open(url);
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
        }
    }

    pub fn observe(
        &self,
        source: impl Fn(&str, bool) + 'static,
        history: impl Fn(bool, bool) + 'static,
        started: impl Fn(u64, String) + 'static,
        completed: impl Fn(u64, bool) + 'static,
    ) -> Result<()> {
        unsafe {
            let mut token = 0;
            self.view.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut id = 0;
                        args.NavigationId(&mut id)?;
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        started(id, take_pwstr(uri));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.view.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut id = 0;
                        let mut success = BOOL::default();
                        args.NavigationId(&mut id)?;
                        args.IsSuccess(&mut success)?;
                        completed(id, success.as_bool());
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.view.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |view, args| {
                    if let Some(view) = view {
                        let mut uri = PWSTR::null();
                        view.Source(&mut uri)?;
                        let url = take_pwstr(uri);
                        let mut document = BOOL::default();
                        if let Some(args) = args {
                            args.IsNewDocument(&mut document)?;
                        }
                        source(&url, document.as_bool());
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.view.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |view, _| {
                    if let Some(view) = view {
                        let mut back = BOOL::default();
                        let mut forward = BOOL::default();
                        view.CanGoBack(&mut back)?;
                        view.CanGoForward(&mut forward)?;
                        history(back.as_bool(), forward.as_bool());
                    }
                    Ok(())
                })),
                &mut token,
            )
        }
    }

    pub fn background(&self, url: &str, content: u32) -> Result<()> {
        // Preserve the runtime's normal white canvas for transparent third-party pages.
        let internal = url == navigation::HOME
            || crate::settings::internal(url)
            || crate::downloads::is_page(url);
        unsafe {
            self.controller
                .cast::<ICoreWebView2Controller2>()?
                .SetDefaultBackgroundColor(color(if internal { content } else { u32::MAX }))
        }
    }

    pub fn navigate(&self, url: &str) -> Result<()> {
        unsafe { self.view.Navigate(&HSTRING::from(url)) }
    }

    pub fn execute(&self, command: Command) -> Result<()> {
        unsafe {
            match command {
                Command::Back => self.view.GoBack(),
                Command::Forward => self.view.GoForward(),
                Command::Reload => self.view.Reload(),
                Command::Stop => self.view.Stop(),
                Command::Home => self.navigate(navigation::HOME),
            }
        }
    }

    pub fn resize(&self, bounds: RECT, visible: bool) -> Result<()> {
        unsafe {
            if bounds.right > bounds.left && bounds.bottom > bounds.top {
                self.controller.SetBounds(bounds)?;
            }
            if self.visible.get() != Some(visible) {
                self.controller.SetIsVisible(visible)?;
                self.visible.set(Some(visible));
                // Best effort on supporting runtimes. Avoid suspending scripts, audio or transfers.
                if let Ok(web) = self.view.cast::<ICoreWebView2_19>() {
                    let level = if visible {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    };
                    let _ = web.SetMemoryUsageTargetLevel(level);
                }
            }
            Ok(())
        }
    }

    pub fn moved(&self) -> Result<()> {
        unsafe { self.controller.NotifyParentWindowPositionChanged() }
    }

    pub fn focus(&self) -> Result<()> {
        unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Release event handlers and child windows before leaving the STA.
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
