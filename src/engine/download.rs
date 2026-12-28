use super::{Engine, Environment};
use std::path::{Path, PathBuf};
use webview2_com::{
    BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
    IsDefaultDownloadDialogOpenChangedEventHandler, Microsoft::Web::WebView2::Win32::*,
    StateChangedEventHandler,
};
use windows::core::{BOOL, HSTRING, Interface, PWSTR, Result};

pub struct Request {
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
    accepted: bool,
}

impl Request {
    pub fn suggested_path(&self) -> Result<PathBuf> {
        read_path(|value| unsafe { self.args.ResultFilePath(value) })
    }

    pub fn size(&self) -> Option<u64> {
        let mut size = -1;
        unsafe {
            self.args
                .DownloadOperation()
                .ok()?
                .TotalBytesToReceive(&mut size)
                .ok()?;
        }
        size.try_into().ok()
    }

    pub fn accept(mut self, path: &Path) -> Result<Operation> {
        let operation = unsafe {
            self.args
                .SetResultFilePath(&HSTRING::from(path.as_os_str()))?;
            self.args.DownloadOperation()?
        };
        self.accepted = true;
        self.deferral_complete()?;
        Ok(Operation(operation))
    }

    fn deferral_complete(&self) -> Result<()> {
        unsafe { self.deferral.Complete() }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        if !self.accepted {
            // Complete the deferral even when the save dialog is dismissed.
            unsafe {
                let _ = self.args.SetCancel(true);
            }
            let _ = self.deferral_complete();
        }
    }
}

fn read_path(get: impl FnOnce(&mut PWSTR) -> Result<()>) -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use webview2_com::CoTaskMemPWSTR;
    let mut value = PWSTR::null();
    get(&mut value)?;
    if value.is_null() {
        return Err(windows::Win32::Foundation::E_POINTER.into());
    }
    let memory = CoTaskMemPWSTR::from(value);
    let pointer = memory.as_ref();
    let wide = unsafe { pointer.as_pcwstr().as_wide() };
    Ok(PathBuf::from(OsString::from_wide(wide)))
}

impl Environment {
    pub fn profile(&self) -> Result<PathBuf> {
        let env = self.0.cast::<ICoreWebView2Environment7>()?;
        read_path(|value| unsafe { env.UserDataFolder(value) })
    }
}

impl Engine {
    pub fn downloads(&self, enqueue: impl Fn(Request) + 'static) -> Result<()> {
        unsafe {
            if let Ok(dialog) = self.view.cast::<ICoreWebView2_9>() {
                dialog.add_IsDefaultDownloadDialogOpenChanged(
                    &IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(
                        |sender, _| {
                            if let Some(view) = sender {
                                let dialog = view.cast::<ICoreWebView2_9>()?;
                                let mut open = BOOL::default();
                                dialog.IsDefaultDownloadDialogOpen(&mut open)?;
                                if open.as_bool() {
                                    dialog.CloseDefaultDownloadDialog()?;
                                }
                            }
                            Ok(())
                        },
                    )),
                    &mut 0,
                )?;
            }
            let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    args.SetHandled(true)?;
                    match args.GetDeferral() {
                        Ok(deferral) => enqueue(Request {
                            args,
                            deferral,
                            accepted: false,
                        }),
                        Err(error) => {
                            args.SetCancel(true)?;
                            return Err(error);
                        }
                    }
                }
                Ok(())
            }));
            self.view
                .cast::<ICoreWebView2_4>()?
                .add_DownloadStarting(&handler, &mut 0)
        }
    }
}

#[derive(Clone)]
pub struct Operation(ICoreWebView2DownloadOperation);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Transferring,
    Complete,
    Interrupted,
    Stopped,
}

pub struct Snapshot {
    pub failure: Option<&'static str>,
    pub state: State,
    pub total: Option<u64>,
    pub received: u64,
    pub resumable: bool,
    pub may_retry: bool,
}

pub struct Subscription {
    operation: Operation,
    bytes: i64,
    state: i64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        unsafe {
            let _ = self.operation.0.remove_BytesReceivedChanged(self.bytes);
            let _ = self.operation.0.remove_StateChanged(self.state);
        }
    }
}

impl Operation {
    pub fn subscribe(&self, notice: impl Fn() + Clone + 'static) -> Result<Subscription> {
        let mut bytes = 0;
        let mut state = 0;
        unsafe {
            let progress = notice.clone();
            self.0.add_BytesReceivedChanged(
                &BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
                    progress();
                    Ok(())
                })),
                &mut bytes,
            )?;
            if let Err(error) = self.0.add_StateChanged(
                &StateChangedEventHandler::create(Box::new(move |_, _| {
                    notice();
                    Ok(())
                })),
                &mut state,
            ) {
                let _ = self.0.remove_BytesReceivedChanged(bytes);
                return Err(error);
            }
        }
        Ok(Subscription {
            operation: self.clone(),
            bytes,
            state,
        })
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        unsafe {
            let (mut total, mut received) = (-1, 0);
            let mut can_resume = BOOL::default();
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            self.0.State(&mut state)?;
            self.0.TotalBytesToReceive(&mut total)?;
            self.0.BytesReceived(&mut received)?;
            let mut may_retry = false;
            let mut failure = None;
            let state = match state {
                COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => State::Complete,
                COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => State::Transferring,
                _ => {
                    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
                    self.0.InterruptReason(&mut reason)?;
                    failure = match reason {
                        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => {
                            Some("Недостаточно места в папке загрузок.")
                        }
                        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => {
                            Some("Нет доступа к файлу загрузки.")
                        }
                        _ => None,
                    };
                    self.0.CanResume(&mut can_resume)?;
                    may_retry = matches!(
                        reason,
                        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE
                            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_HASH_MISMATCH
                            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_SHORT
                    );
                    if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                        State::Stopped
                    } else {
                        State::Interrupted
                    }
                }
            };
            Ok(Snapshot {
                failure,
                state,
                total: u64::try_from(total).ok(),
                received: received.max(0) as u64,
                resumable: can_resume.as_bool(),
                may_retry,
            })
        }
    }

    pub fn pause(&self) -> Result<()> {
        unsafe { self.0.Pause() }
    }
    pub fn resume(&self) -> Result<()> {
        unsafe { self.0.Resume() }
    }
    pub fn cancel(&self) -> Result<()> {
        unsafe { self.0.Cancel() }
    }
}
