use super::{Engine, start_page::source_url};
use crate::settings;
use serde_json::{Value, json};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::Foundation::{E_FAIL, E_INVALIDARG},
    core::{BOOL, HSTRING, Interface, PWSTR, Result},
};

fn send(view: &ICoreWebView2, data: Value) -> Result<()> {
    if settings::internal(&source_url(view)?) {
        unsafe { view.PostWebMessageAsJson(&HSTRING::from(data.to_string()))? }
    }
    Ok(())
}
fn reply(view: &ICoreWebView2, result: Result<Value>) -> Result<()> {
    send(
        view,
        result.unwrap_or_else(|e| json!({"error":e.to_string()})),
    )
}
fn done(view: ICoreWebView2) -> impl FnOnce(Result<()>) -> Result<()> {
    move |result| reply(&view, result.map(|_| json!({"done":true})))
}
const KINDS: [(&str, COREWEBVIEW2_PERMISSION_KIND); 4] = [
    ("Camera", COREWEBVIEW2_PERMISSION_KIND_CAMERA),
    ("Microphone", COREWEBVIEW2_PERMISSION_KIND_MICROPHONE),
    ("Location", COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION),
    ("Notifications", COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS),
];
impl Engine {
    fn user_profile<T: Interface>(&self) -> Result<T> {
        unsafe { self.view.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
    }
    pub fn preferences_url(&self) -> Result<String> {
        source_url(&self.view)
    }
    pub fn publish_preferences(&self, data: &Value) -> Result<()> {
        if settings::internal(&source_url(&self.view)?) {
            send(&self.view, data.clone())?
        }
        Ok(())
    }
    pub fn clear(
        &self,
        hwnd: windows::Win32::Foundation::HWND,
        c: crate::privacy::Clear,
    ) -> Result<()> {
        let mut mask = 0;
        for (on, kind) in [
            (c.cache, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE),
            (c.site, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE),
            (c.history, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY),
            (c.cookies, COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES),
            (
                c.downloads,
                COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY,
            ),
        ] {
            if on {
                mask |= kind.0
            }
        }
        let end = crate::updates::now() + 1;
        let since = if c.hours == 0 {
            0
        } else {
            end.saturating_sub(c.hours * 3600)
        };
        let view = self.view.clone();
        let permissions = if c.permissions {
            Some(self.user_profile::<ICoreWebView2Profile4>()?)
        } else {
            None
        };
        let finish = move |r: Result<()>| {
            let result = r.and_then(|_| c.local(hwnd, since));
            if result.is_ok()
                && let Some(profile) = permissions
            {
                let target = profile.clone();
                let owner = view.clone();
                let started = unsafe {
                    profile.GetNonDefaultPermissionSettings(
                        &GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
                            move |result, list| match result
                                .and_then(|_| list.ok_or_else(|| E_FAIL.into()))
                            {
                                Ok(list) => reset_rules(target, owner, list, 0),
                                Err(e) => done(owner)(Err(e)),
                            },
                        )),
                    )
                };
                return match started {
                    Ok(()) => Ok(()),
                    Err(e) => done(view)(Err(e)),
                };
            }
            done(view)(result)
        };
        if mask == 0 {
            return finish(Ok(()));
        }
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(finish));
        let profile = self.user_profile::<ICoreWebView2Profile2>()?;
        let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(mask);
        unsafe {
            if since == 0 {
                profile.ClearBrowsingData(kinds, &handler)
            } else {
                profile.ClearBrowsingDataInTimeRange(kinds, since as f64, end as f64, &handler)
            }
        }
    }
    pub fn permission(&self, origin: &str, kind: &str, state: &str) -> Result<()> {
        let kind = KINDS.iter().find(|k| k.0 == kind).ok_or(E_INVALIDARG)?.1;
        let state = match state {
            "Allow" => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
            "Block" => COREWEBVIEW2_PERMISSION_STATE_DENY,
            "Default" => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            _ => return Err(E_INVALIDARG.into()),
        };
        unsafe {
            self.user_profile::<ICoreWebView2Profile4>()?
                .SetPermissionState(
                    kind,
                    &HSTRING::from(origin),
                    state,
                    &SetPermissionStateCompletedHandler::create(Box::new(done(self.view.clone()))),
                )
        }
    }
    pub fn permissions(&self) -> Result<()> {
        let view = self.view.clone();
        unsafe {
            self.user_profile::<ICoreWebView2Profile4>()?
                .GetNonDefaultPermissionSettings(
                    &GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
                        move |result, list| {
                            reply(&view, result.and_then(|_| permission_rows(list)))
                        },
                    )),
                )
        }
    }
    pub fn install(&self, path: &std::path::Path) -> Result<()> {
        let complete = done(self.view.clone());
        unsafe {
            self.user_profile::<ICoreWebView2Profile7>()?
                .AddBrowserExtension(
                    &HSTRING::from(path.as_os_str()),
                    &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, _| {
                        complete(r)
                    })),
                )
        }
    }
    pub fn extensions(&self, action: Option<(String, Option<bool>)>) -> Result<()> {
        let view = self.view.clone();
        unsafe {
            self.user_profile::<ICoreWebView2Profile7>()?
                .GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(
                    Box::new(move |result, list| {
                        let result = result.and_then(|_| extension_rows(&view, list, action));
                        match result {
                            Ok(None) => Ok(()),
                            Ok(Some(data)) => send(&view, data),
                            Err(e) => reply(&view, Err(e)),
                        }
                    }),
                ))
        }
    }
}

fn permission_rows(list: Option<ICoreWebView2PermissionSettingCollectionView>) -> Result<Value> {
    unsafe {
        let list = list.ok_or(E_FAIL)?;
        let mut count = 0;
        list.Count(&mut count)?;
        let mut rows = vec![];
        for i in 0..count {
            let item = list.GetValueAtIndex(i)?;
            let mut kind = COREWEBVIEW2_PERMISSION_KIND_CAMERA;
            item.PermissionKind(&mut kind)?;
            let Some((name, _)) = KINDS.iter().find(|k| k.1 == kind) else {
                continue;
            };
            let mut state = COREWEBVIEW2_PERMISSION_STATE_DEFAULT;
            item.PermissionState(&mut state)?;
            let mut origin = PWSTR::null();
            item.PermissionOrigin(&mut origin)?;
            rows.push(json!({"origin":take_pwstr(origin),"kind":name,"state":if state==COREWEBVIEW2_PERMISSION_STATE_ALLOW{"Allow"}else{"Block"}}));
        }
        Ok(json!({"permissions":rows}))
    }
}
fn extension_rows(
    view: &ICoreWebView2,
    list: Option<ICoreWebView2BrowserExtensionList>,
    action: Option<(String, Option<bool>)>,
) -> Result<Option<Value>> {
    unsafe {
        let list = list.ok_or(E_FAIL)?;
        let mut count = 0;
        list.Count(&mut count)?;
        let mut rows = vec![];
        for i in 0..count {
            let item = list.GetValueAtIndex(i)?;
            let mut id = PWSTR::null();
            item.Id(&mut id)?;
            let id = take_pwstr(id);
            // WebView2 also reports its built-in Clipboard and PDF components.
            if matches!(
                id.as_str(),
                "dgiklkfkllikcanfonkcabmbdfmgleag" | "mhjfbmdgcfjbbpaeojofohoefgiehjai"
            ) {
                continue;
            }
            if let Some((target, enabled)) = &action {
                if target == &id {
                    let complete = Box::new(done(view.clone()));
                    match enabled {
                        Some(value) => item.Enable(
                            *value,
                            &BrowserExtensionEnableCompletedHandler::create(complete),
                        )?,
                        None => {
                            item.Remove(&BrowserExtensionRemoveCompletedHandler::create(complete))?
                        }
                    }
                    return Ok(None);
                }
                continue;
            }
            let mut enabled = BOOL::default();
            item.IsEnabled(&mut enabled)?;
            let mut name = PWSTR::null();
            item.Name(&mut name)?;
            rows.push(json!({"id":id,"name":take_pwstr(name),"enabled":enabled.as_bool()}));
        }
        if action.is_some() {
            return Err(E_INVALIDARG.into());
        }
        Ok(Some(json!({"extensions":rows})))
    }
}

fn reset_rules(
    profile: ICoreWebView2Profile4,
    view: ICoreWebView2,
    list: ICoreWebView2PermissionSettingCollectionView,
    index: u32,
) -> Result<()> {
    let target = profile.clone();
    let owner = view.clone();
    // Keep the enumerated snapshot alive until the last asynchronous callback.
    let result = (|| unsafe {
        let mut count = 0;
        list.Count(&mut count)?;
        if index >= count {
            return done(view.clone())(Ok(()));
        }
        let item = list.GetValueAtIndex(index)?;
        let mut kind = COREWEBVIEW2_PERMISSION_KIND_CAMERA;
        item.PermissionKind(&mut kind)?;
        let mut origin = PWSTR::null();
        item.PermissionOrigin(&mut origin)?;
        profile.SetPermissionState(
            kind,
            &HSTRING::from(take_pwstr(origin)),
            COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            &SetPermissionStateCompletedHandler::create(Box::new(move |r| match r {
                Ok(()) => reset_rules(target, owner, list, index + 1),
                Err(e) => done(owner)(Err(e)),
            })),
        )
    })();
    match result {
        Ok(()) => Ok(()),
        Err(e) => done(view)(Err(e)),
    }
}
