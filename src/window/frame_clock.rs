//! One-shot animation frames on the existing UI thread.
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_FAILED, WAIT_OBJECT_0, WPARAM},
        Graphics::Gdi::*,
        System::Threading::*,
        UI::WindowsAndMessaging::*,
    },
    core::{Error, PCWSTR, Result},
};

struct Clock {
    timer: HANDLE,
    monitor: HMONITOR,
    interval: Duration,
    last_frame: Option<Instant>,
    pending: [Option<(HWND, usize)>; 3],
}

impl Drop for Clock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.timer);
        }
    }
}

thread_local! {
    static CLOCK: RefCell<Option<Clock>> = const { RefCell::new(None) };
    static NATIVE_LOOP: Cell<bool> = const { Cell::new(false) };
}

pub fn start() {
    let timer = unsafe {
        CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            SYNCHRONIZATION_SYNCHRONIZE.0 | TIMER_MODIFY_STATE.0,
        )
    };
    if let Ok(timer) = timer {
        CLOCK.set(Some(Clock {
            timer,
            monitor: HMONITOR::default(),
            interval: Duration::from_millis(16),
            last_frame: None,
            pending: [None; 3],
        }));
    }
}

pub fn stop() {
    drop(CLOCK.take());
}

pub fn display_changed() {
    CLOCK.with_borrow_mut(|clock| {
        if let Some(clock) = clock {
            clock.monitor = HMONITOR::default();
        }
    });
}

pub fn native_loop(active: bool) {
    NATIVE_LOOP.set(active);
    if active {
        CLOCK.with_borrow_mut(|clock| {
            if let Some(clock) = clock {
                for (hwnd, id) in std::mem::take(&mut clock.pending).into_iter().flatten() {
                    unsafe {
                        SetTimer(Some(hwnd), id, crate::animation::FRAME, None);
                    }
                }
            }
        });
    }
}

pub fn request(hwnd: HWND, id: usize) -> bool {
    let scheduled = CLOCK.with_borrow_mut(|clock| {
        let Some(clock) = clock.as_mut().filter(|_| !NATIVE_LOOP.get()) else {
            return false;
        };
        let entry = Some((hwnd, id));
        if clock.pending.contains(&entry) {
            return true;
        }
        if clock.pending.iter().all(Option::is_none) {
            let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            if monitor != clock.monitor {
                clock.monitor = monitor;
                clock.interval = Duration::from_secs_f64(1. / f64::from(refresh_rate(monitor)));
            }
            let remaining = clock.last_frame.map_or(clock.interval, |last| {
                clock.interval.saturating_sub(last.elapsed())
            });
            let due = -(remaining.as_nanos() as i64 / 100).max(2500);
            if unsafe { SetWaitableTimer(clock.timer, &due, 0, None, None, false) }.is_err() {
                return false;
            }
        }
        if let Some(slot) = clock.pending.iter_mut().find(|slot| slot.is_none()) {
            *slot = entry;
            return true;
        }
        false
    });
    scheduled || unsafe { SetTimer(Some(hwnd), id, crate::animation::FRAME, None) != 0 }
}

pub fn cancel(hwnd: HWND, id: usize) {
    CLOCK.with_borrow_mut(|clock| {
        if let Some(clock) = clock {
            for entry in &mut clock.pending {
                if *entry == Some((hwnd, id)) {
                    *entry = None;
                }
            }
            if clock.pending.iter().all(Option::is_none) {
                unsafe {
                    let _ = CancelWaitableTimer(clock.timer);
                }
            }
        }
    });
    unsafe {
        let _ = KillTimer(Some(hwnd), id);
    }
}

pub fn next_message(msg: &mut MSG) -> Result<bool> {
    loop {
        let timer = CLOCK.with_borrow(|clock| {
            clock
                .as_ref()
                .filter(|clock| clock.pending.iter().any(Option::is_some))
                .map(|clock| clock.timer)
        });
        let wait = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(timer.as_slice()),
                u32::MAX,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if wait == WAIT_FAILED {
            return Err(Error::from_thread());
        }
        if timer.is_some() && wait == WAIT_OBJECT_0 {
            let frames = CLOCK.with_borrow_mut(|clock| {
                let clock = clock.as_mut().unwrap();
                clock.last_frame = Some(Instant::now());
                std::mem::take(&mut clock.pending)
            });
            for (hwnd, id) in frames.into_iter().flatten() {
                // Send on this STA after releasing the clock borrow. A frame may rearm it.
                unsafe {
                    SendMessageW(hwnd, WM_TIMER, Some(WPARAM(id)), Some(LPARAM(0)));
                }
            }
        }
        if unsafe { PeekMessageW(msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            return Ok(msg.message != WM_QUIT);
        }
    }
}

fn refresh_rate(monitor: HMONITOR) -> u32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    unsafe {
        if GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool()
            && EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            return mode.dmDisplayFrequency.clamp(30, 144);
        }
    }
    60
}
