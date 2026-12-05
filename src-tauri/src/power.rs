use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Idle,
    Requested,
    Failed,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Requested {
        _request: SystemRequest,
    },
    Failed(Instant),
    Closed,
}

#[derive(Default)]
pub struct KeepAwake(Mutex<State>);

impl KeepAwake {
    pub fn update(&self, required: bool) {
        let mut state = self.0.lock().unwrap();
        if matches!(*state, State::Closed) {
            return;
        }
        if !required {
            *state = State::Idle;
            return;
        }
        match *state {
            State::Requested { .. } => return,
            State::Failed(last_attempt) if last_attempt.elapsed() < Duration::from_secs(30) => {
                return;
            }
            _ => {}
        }
        *state = match SystemRequest::acquire() {
            Ok(request) => State::Requested { _request: request },
            Err(_) => State::Failed(Instant::now()),
        };
    }

    pub fn status(&self) -> Status {
        match *self.0.lock().unwrap() {
            State::Requested { .. } => Status::Requested,
            State::Failed(_) => Status::Failed,
            _ => Status::Idle,
        }
    }

    pub fn close(&self) {
        *self.0.lock().unwrap() = State::Closed;
    }
}

#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{
        Power::{
            PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
        },
        SystemServices::POWER_REQUEST_CONTEXT_VERSION,
        Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
    },
};

#[cfg(windows)]
struct SystemRequest(OwnedHandle);

#[cfg(windows)]
impl SystemRequest {
    fn acquire() -> std::io::Result<Self> {
        let mut reason: Vec<u16> = "CHIMON 开发信工作台正在处理任务"
            .encode_utf16()
            .chain([0])
            .collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // The context and its terminated string stay valid through this call.
        let raw = unsafe { PowerCreateRequest(&context) };
        if raw == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        // Own even a request that cannot be activated, so the handle is always closed.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        if unsafe { PowerSetRequest(handle.as_raw_handle(), PowerRequestSystemRequired) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}

#[cfg(windows)]
impl Drop for SystemRequest {
    fn drop(&mut self) {
        // The handle is live until the field is dropped, after this call.
        unsafe { PowerClearRequest(self.0.as_raw_handle(), PowerRequestSystemRequired) };
    }
}

#[cfg(not(windows))]
struct SystemRequest;

#[cfg(not(windows))]
impl SystemRequest {
    fn acquire() -> std::io::Result<Self> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}
