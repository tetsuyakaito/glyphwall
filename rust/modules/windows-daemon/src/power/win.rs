// SPDX-License-Identifier: GPL-3.0-or-later
//! Hidden thread-affine watcher. No global hooks, registry or power mutations.
use super::{Signals, POWER_SETTING};
use crate::Stamp;
use std::{
    cell::Cell,
    marker::PhantomData,
    mem::size_of,
    ptr::{null, null_mut},
    rc::Rc,
    time::Instant,
};
use windows_sys::core::GUID;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        Diagnostics::Debug::ReadProcessMemory,
        LibraryLoader::GetModuleHandleW,
        Power::{
            GetSystemPowerStatus, RegisterPowerSettingNotification,
            UnregisterPowerSettingNotification, HPOWERNOTIFY, SYSTEM_POWER_STATUS,
        },
        RemoteDesktop::{
            ProcessIdToSessionId, WTSFreeMemory, WTSQuerySessionInformationW,
            WTSRegisterSessionNotification, WTSSessionInfoEx, WTSUnRegisterSessionNotification,
            NOTIFY_FOR_THIS_SESSION, WTSINFOEXW, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
        },
        Threading::{GetCurrentProcess, GetCurrentProcessId},
    },
    UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, UnregisterClassW,
        DEVICE_NOTIFY_WINDOW_HANDLE, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT,
        WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_POPUP,
    },
};
const DISPLAY: GUID = GUID::from_u128(0x2b84c20e_ad23_4ddf_93db_05ffbd7efca5);
thread_local! {
    static SIGNALS:Cell<Signals>=Cell::new(Signals::default());
    static FOREGROUND:Cell<Option<Instant>>=const{Cell::new(None)};
    static ACTIVE:Cell<bool>=const{Cell::new(false)};
    static SESSION:Cell<Option<u32>>=const{Cell::new(None)};
}
unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if ACTIVE.with(Cell::get) {
        FOREGROUND.with(|event| event.set(Some(Instant::now())));
    }
}
unsafe extern "system" fn dispatch(w: HWND, msg: u32, what: WPARAM, data: LPARAM) -> LRESULT {
    if ACTIVE.with(Cell::get) {
        if msg == WM_WTSSESSION_CHANGE && SESSION.with(Cell::get).is_none_or(|s| data as u32 == s) {
            SIGNALS.with(|slot| {
                let mut s = slot.get();
                s.session(what as u32);
                slot.set(s);
            });
        } else if msg == WM_POWERBROADCAST {
            let mut bytes = [0u8; 24];
            let mut count = 0usize;
            // The event payload is optional. Use a bounded, checked copy from our
            // own address space rather than dereferencing an arbitrary LPARAM.
            let valid = what as u32 == POWER_SETTING
                && data != 0
                && unsafe {
                    ReadProcessMemory(
                        GetCurrentProcess(),
                        data as *const _,
                        bytes.as_mut_ptr().cast(),
                        bytes.len(),
                        &mut count,
                    )
                } != 0
                && count == bytes.len();
            SIGNALS.with(|slot| {
                let mut s = slot.get();
                s.power(what as u32, valid.then_some(&bytes));
                slot.set(s);
            });
            return 1;
        }
    }
    unsafe { DefWindowProcW(w, msg, what, data) }
}
fn initial_lock() -> bool {
    let mut ptr = null_mut();
    let mut bytes = 0u32;
    if unsafe {
        WTSQuerySessionInformationW(
            null_mut(),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut ptr,
            &mut bytes,
        )
    } == 0
    {
        return false;
    }
    let locked = if !ptr.is_null() && bytes as usize >= size_of::<WTSINFOEXW>() {
        let v = unsafe { std::ptr::read_unaligned(ptr.cast::<WTSINFOEXW>()) };
        v.Level == 1
            && unsafe { v.Data.WTSInfoExLevel1.SessionFlags } == WTS_SESSIONSTATE_LOCK as i32
    } else {
        false
    };
    if !ptr.is_null() {
        unsafe {
            WTSFreeMemory(ptr.cast());
        }
    }
    locked
}
pub fn system_sample() -> Option<(u8, u8)> {
    let mut v = SYSTEM_POWER_STATUS::default();
    (unsafe { GetSystemPowerStatus(&mut v) } != 0).then_some((v.ACLineStatus, v.SystemStatusFlag))
}
pub struct Watcher {
    window: HWND,
    display: HPOWERNOTIFY,
    foreground: HWINEVENTHOOK,
    registered_session: bool,
    registered_class: bool,
    class: Vec<u16>,
    owned: bool,
    module: windows_sys::Win32::Foundation::HMODULE,
    _thread: PhantomData<Rc<()>>,
}
impl Watcher {
    pub fn new() -> Self {
        let mut v = Self {
            window: null_mut(),
            display: 0,
            foreground: null_mut(),
            registered_session: false,
            registered_class: false,
            class: "Glyphfall.Power".encode_utf16().chain([0]).collect(),
            owned: false,
            module: unsafe { GetModuleHandleW(null()) },
            _thread: PhantomData,
        };
        if ACTIVE.with(|b| b.replace(true)) {
            return v;
        }
        v.owned = true;
        FOREGROUND.with(|event| event.set(None));
        // As in the baseline, only a metadata-free out-of-context notification
        // on the registering thread. No DLL injection or process callbacks.
        v.foreground = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        SIGNALS.with(|slot| slot.set(Signals::default()));
        let mut session = 0;
        SESSION.with(|s| {
            s.set(
                (unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) } != 0)
                    .then_some(session),
            )
        });
        let cls = WNDCLASSW {
            lpfnWndProc: Some(dispatch),
            hInstance: v.module,
            lpszClassName: v.class.as_ptr(),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&cls) } == 0 {
            return v;
        }
        v.registered_class = true;
        v.window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                v.class.as_ptr(),
                [0u16].as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                v.module,
                null(),
            )
        };
        if !v.window.is_null() {
            v.registered_session =
                unsafe { WTSRegisterSessionNotification(v.window, NOTIFY_FOR_THIS_SESSION) } != 0;
            if v.registered_session {
                SIGNALS.with(|slot| {
                    let mut s = slot.get();
                    s.locked = initial_lock();
                    slot.set(s);
                });
            }
            v.display = unsafe {
                RegisterPowerSettingNotification(v.window, &DISPLAY, DEVICE_NOTIFY_WINDOW_HANDLE)
            };
        }
        v
    }
    pub fn signals(&self, now: Stamp) -> Signals {
        if self.owned {
            let mut state = SIGNALS.with(Cell::get);
            if let Some(foreground) = FOREGROUND.with(Cell::take) {
                let elapsed =
                    Stamp::try_from(foreground.elapsed().as_nanos()).unwrap_or(Stamp::MAX);
                state.foreground = Some(
                    now.saturating_add(super::FOREGROUND_DELAY)
                        .saturating_sub(elapsed),
                );
                SIGNALS.with(|slot| slot.set(state));
            }
            state
        } else {
            Signals::default()
        }
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        if !self.foreground.is_null() {
            unsafe { UnhookWinEvent(self.foreground) };
        }
        FOREGROUND.with(|event| event.set(None));
        if self.display != 0 {
            unsafe { UnregisterPowerSettingNotification(self.display) };
        }
        if self.registered_session {
            unsafe { WTSUnRegisterSessionNotification(self.window) };
        }
        if !self.window.is_null() {
            unsafe { DestroyWindow(self.window) };
        }
        if self.registered_class {
            unsafe { UnregisterClassW(self.class.as_ptr(), self.module) };
        }
        ACTIVE.with(|b| b.set(false));
        SESSION.with(|s| s.set(None));
    }
}
