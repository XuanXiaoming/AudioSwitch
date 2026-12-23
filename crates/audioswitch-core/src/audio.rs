#![allow(non_snake_case)]
//! Windows Core Audio interop: endpoint enumeration, default-device switching and
//! device-change notifications.
//!
//! All COM work lives on one dedicated MTA worker thread. The UI thread talks to it
//! through a request channel; the notification callback never blocks and never calls
//! COM, it only posts a message to the tray window.

use crate::config::Flow;
use crate::rules::{Device, Snapshot};
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice, IMMDeviceCollection, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eCapture, eCommunications,
    eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToStringAlloc};
#[allow(unused_imports)]
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT as _PROPVARIANT;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{GUID, HRESULT, IUnknown, PCWSTR, PWSTR, interface, implement};

/// Window message posted when any endpoint changes state / is added / removed.
pub const WM_AUDIO_EVENT: u32 = WM_APP + 0x41;
/// Window message posted when the OS default endpoint changes for any role.
pub const WM_DEFAULT_EVENT: u32 = WM_APP + 0x42;

const CLSID_CPOLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const PKEY_DEVICE_ENUMERATOR_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 24,
};
const PKEY_AUDIOENDPOINT_STABLE_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e),
    pid: 12,
};

/// Undocumented but stable `IPolicyConfig` COM interface exposed by AudioSes.dll.
/// Layout matches the Windows 7+ header; `SetDefaultEndpoint` is vtable slot 13.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn GetMixFormat(&self, device_name: PCWSTR, pp_device_format: *mut *mut core::ffi::c_void) -> HRESULT;
    unsafe fn GetDeviceFormat(&self, device_name: PCWSTR, b_default: i32, pp_device_format: *mut *mut core::ffi::c_void) -> HRESULT;
    unsafe fn ResetDeviceFormat(&self, device_name: PCWSTR) -> HRESULT;
    unsafe fn SetDeviceFormat(&self, device_name: PCWSTR, p_endpoint_format: *mut core::ffi::c_void, p_mix_format: *mut core::ffi::c_void) -> HRESULT;
    unsafe fn GetProcessingPeriod(&self, device_name: PCWSTR, b_default: i32, pmft_default_period: *mut i64, pmft_minimum_period: *mut i64) -> HRESULT;
    unsafe fn SetProcessingPeriod(&self, device_name: PCWSTR, pmft_period: *mut i64) -> HRESULT;
    unsafe fn GetShareMode(&self, device_name: PCWSTR, p_mode: *mut core::ffi::c_void) -> HRESULT;
    unsafe fn SetShareMode(&self, device_name: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    unsafe fn GetPropertyValue(&self, device_name: PCWSTR, key: *const PROPERTYKEY, pv: *mut PROPVARIANT) -> HRESULT;
    unsafe fn SetPropertyValue(&self, device_name: PCWSTR, key: *const PROPERTYKEY, pv: *const PROPVARIANT) -> HRESULT;
    unsafe fn SetDefaultEndpoint(&self, device_name: PCWSTR, role: ERole) -> HRESULT;
    unsafe fn SetEndpointVisibility(&self, device_name: PCWSTR, visible: i32) -> HRESULT;
}

pub enum AudioRequest {
    Snapshot { reply: Sender<Result<Snapshot, String>> },
    SetDefault { flow: Option<Flow>, id: String, reply: Sender<Result<(), String>> },
    Reconcile { reply: Sender<Result<Snapshot, String>> },
}

pub struct AudioHandle {
    tx: Sender<AudioRequest>,
}

impl AudioHandle {
    pub fn snapshot(&self) -> Result<Snapshot, String> {
        let (tx, rx) = mpsc::channel();
        self.tx.send(AudioRequest::Snapshot { reply: tx }).map_err(|_| "audio thread stopped".to_string())?;
        rx.recv().map_err(|_| "audio thread stopped".to_string())?
    }

    pub fn set_default(&self, id: &str) -> Result<(), String> {
        self.set_default_impl(None, id)
    }

    /// Like `set_default`, but skips the endpoint lookup when the flow is known.
    pub fn set_default_for(&self, flow: Flow, id: &str) -> Result<(), String> {
        self.set_default_impl(Some(flow), id)
    }

    fn set_default_impl(&self, flow: Option<Flow>, id: &str) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(AudioRequest::SetDefault { flow, id: id.to_string(), reply: tx })
            .map_err(|_| "audio thread stopped".to_string())?;
        rx.recv().map_err(|_| "audio thread stopped".to_string())?
    }

    pub fn reconcile(&self) -> Result<Snapshot, String> {
        let (tx, rx) = mpsc::channel();
        self.tx.send(AudioRequest::Reconcile { reply: tx }).map_err(|_| "audio thread stopped".to_string())?;
        rx.recv().map_err(|_| "audio thread stopped".to_string())?
    }
}

impl Drop for AudioHandle {
    fn drop(&mut self) {
        // Closing the channel ends the worker loop.
    }
}

#[implement(IMMNotificationClient)]
struct NotificationClient {
    hwnd: isize,
}

impl NotificationClient {
    fn notify_msg(&self, msg: u32) {
        if self.hwnd != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.hwnd as *mut core::ffi::c_void)), msg, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn notify(&self) {
        self.notify_msg(WM_AUDIO_EVENT);
    }
}

impl IMMNotificationClient_Impl for NotificationClient_Impl {
    fn OnDeviceStateChanged(&self, _pwstrdeviceid: &PCWSTR, _dwnewstate: windows::Win32::Media::Audio::DEVICE_STATE) -> windows::core::Result<()> {
        self.notify();
        Ok(())
    }
    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        self.notify();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        self.notify();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, _role: ERole, _pwstrdefaultdeviceid: &PCWSTR) -> windows::core::Result<()> {
        // Default changes never trigger automatic switching, but they do drive the
        // OSD notification so every current-device change is shown to the user.
        self.notify_msg(WM_DEFAULT_EVENT);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _pwstrdeviceid: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        self.notify();
        Ok(())
    }
}

struct Worker {
    enumerator: Option<IMMDeviceEnumerator>,
    client: Option<IMMNotificationClient>,
}

impl Worker {
    fn new(notify_hwnd: isize) -> Self {
        let client: IMMNotificationClient = NotificationClient { hwnd: notify_hwnd }.into();
        let _ = notify_hwnd;
        Self { enumerator: None, client: Some(client) }
    }

    fn ensure_enumerator(&mut self) -> Result<IMMDeviceEnumerator, String> {
        if let Some(e) = &self.enumerator {
            return Ok(e.clone());
        }
        let enumerator: IMMDeviceEnumerator = unsafe {
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator unavailable: {e}"))?
        };
        if let Some(client) = &self.client {
            unsafe {
                enumerator
                    .RegisterEndpointNotificationCallback(client)
                    .map_err(|e| format!("RegisterEndpointNotificationCallback failed: {e}"))?;
            }
        }
        self.enumerator = Some(enumerator.clone());
        Ok(enumerator)
    }

    fn reset_enumerator(&mut self) -> Result<IMMDeviceEnumerator, String> {
        if let (Some(e), Some(c)) = (self.enumerator.take(), self.client.as_ref()) {
            unsafe {
                let _ = e.UnregisterEndpointNotificationCallback(c);
            }
        }
        self.ensure_enumerator()
    }

    fn snapshot(&mut self) -> Result<Snapshot, String> {
        let enumerator = self.ensure_enumerator()?;
        enumerate_snapshot(&enumerator)
    }

    fn set_default(&mut self, flow: Option<Flow>, id: &str) -> Result<(), String> {
        let enumerator = self.ensure_enumerator()?;
        let policy: IPolicyConfig = unsafe {
            CoCreateInstance(&CLSID_CPOLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                .map_err(|e| format!("IPolicyConfig unavailable: {e}"))?
        };
        let data_flow = match flow {
            Some(Flow::Output) => eRender,
            Some(Flow::Input) => eCapture,
            None => {
                if id_exists(&enumerator, eRender, id)? {
                    eRender
                } else if id_exists(&enumerator, eCapture, id)? {
                    eCapture
                } else {
                    eRender
                }
            }
        };
        set_default_on(&policy, &enumerator, data_flow, id)
    }
}

fn set_default_on(policy: &IPolicyConfig, enumerator: &IMMDeviceEnumerator, flow_data_flow: EDataFlow, id: &str) -> Result<(), String> {
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    for role in [eConsole, eMultimedia, eCommunications] {
        let current = default_id_for(enumerator, flow_data_flow, role)?;
        if current.as_deref() == Some(id) {
            continue;
        }
        let hr = unsafe { policy.SetDefaultEndpoint(PCWSTR(wide.as_ptr()), role) };
        if hr.is_err() {
            return Err(format!("SetDefaultEndpoint({role:?}) failed: 0x{:08X}", hr.0 as u32));
        }
    }
    Ok(())
}

fn id_exists(enumerator: &IMMDeviceEnumerator, flow: EDataFlow, id: &str) -> Result<bool, String> {
    let collection = unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }
        .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
    let count = unsafe { collection.GetCount() }.map_err(|e| format!("GetCount failed: {e}"))?;
    for i in 0..count {
        let dev = unsafe { collection.Item(i) }.map_err(|e| format!("Item failed: {e}"))?;
        if device_id(&dev)? == id {
            return Ok(true);
        }
    }
    Ok(false)
}

fn device_id(dev: &IMMDevice) -> Result<String, String> {
    let pw = unsafe { dev.GetId() }.map_err(|e| format!("GetId failed: {e}"))?;
    let s = unsafe { pw.to_string() }.map_err(|e| format!("bad device id: {e}"))?;
    Ok(s)
}

fn default_id_for(enumerator: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Result<Option<String>, String> {
    match unsafe { enumerator.GetDefaultAudioEndpoint(flow, role) } {
        Ok(dev) => Ok(Some(device_id(&dev)?)),
        Err(_) => Ok(None),
    }
}

fn prop_string(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let value = store.GetValue(key).ok()?;
        let pw = PropVariantToStringAlloc(&value).ok()?;
        if pw.0.is_null() {
            return None;
        }
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
        s
    }
}

fn enumerate_flow(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    config_flow: Flow,
    default_multimedia: Option<&str>,
) -> Result<Vec<Device>, String> {
    let collection: IMMDeviceCollection = unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) }
        .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
    let count = unsafe { collection.GetCount() }.map_err(|e| format!("GetCount failed: {e}"))?;
    let mut devices = Vec::with_capacity(count as usize);
    for i in 0..count {
        let dev = unsafe { collection.Item(i) }.map_err(|e| format!("Item failed: {e}"))?;
        let state = unsafe { dev.GetState() }.unwrap_or(DEVICE_STATE_ACTIVE);
        let active = state == DEVICE_STATE_ACTIVE;
        if !active {
            continue;
        }
        let id = device_id(&dev)?;
        let store = unsafe { dev.OpenPropertyStore(STGM_READ) }.map_err(|e| format!("OpenPropertyStore failed: {e}"))?;
        let name = prop_string(&store, &PKEY_DEVICE_FRIENDLY_NAME).filter(|s| !s.is_empty()).unwrap_or_else(|| "Unknown device".into());
        let enumerator_name = prop_string(&store, &PKEY_DEVICE_ENUMERATOR_NAME).unwrap_or_default();
        let key = prop_string(&store, &PKEY_AUDIOENDPOINT_STABLE_ID).filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone());
        let is_default = default_multimedia.map(|d| d == id).unwrap_or(false);
        devices.push(Device {
            key,
            id,
            name,
            flow: config_flow,
            enumerator: enumerator_name,
            active,
            is_default,
        });
    }
    Ok(devices)
}

fn enumerate_snapshot(enumerator: &IMMDeviceEnumerator) -> Result<Snapshot, String> {
    let mut defaults: HashMap<Flow, Option<String>> = HashMap::new();
    let out_default = default_id_for(enumerator, eRender, eMultimedia)?;
    let in_default = default_id_for(enumerator, eCapture, eMultimedia)?;
    defaults.insert(Flow::Output, out_default.clone());
    defaults.insert(Flow::Input, in_default.clone());
    let mut devices = enumerate_flow(enumerator, eRender, Flow::Output, out_default.as_deref())?;
    devices.extend(enumerate_flow(enumerator, eCapture, Flow::Input, in_default.as_deref())?);
    Ok(Snapshot { devices, defaults })
}

/// Spawn the dedicated COM worker thread. `notify_hwnd` receives `WM_AUDIO_EVENT`
/// on endpoint changes; pass 0 for one-shot enumeration (settings window).
pub fn spawn_audio_thread(notify_hwnd: isize) -> AudioHandle {
    let (tx, rx) = mpsc::channel::<AudioRequest>();
    std::thread::Builder::new()
        .name("audioswitch-audio".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut worker = Worker::new(notify_hwnd);
            // Best-effort early registration so the first device event is not missed.
            let _ = worker.ensure_enumerator();
            while let Ok(req) = rx.recv() {
                match req {
                    AudioRequest::Snapshot { reply } => {
                        let _ = reply.send(worker.snapshot());
                    }
                    AudioRequest::SetDefault { flow, id, reply } => {
                        let _ = reply.send(worker.set_default(flow, &id));
                    }
                    AudioRequest::Reconcile { reply } => {
                        let res = worker.reset_enumerator().and_then(|e| enumerate_snapshot(&e));
                        let _ = reply.send(res);
                    }
                }
            }
            if let (Some(e), Some(c)) = (worker.enumerator.take(), worker.client.as_ref()) {
                unsafe {
                    let _ = e.UnregisterEndpointNotificationCallback(c);
                }
            }
            drop(worker.client.take());
            unsafe {
                CoUninitialize();
            }
        })
        .expect("failed to spawn audio thread");
    AudioHandle { tx }
}

/// For tests and caller-side string checks.
#[allow(dead_code)]
fn _unused(_: PWSTR) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_enumerate_real_devices() {
        let handle = spawn_audio_thread(0);
        let snap = handle.snapshot().expect("snapshot should work on a normal Windows session");
        // Every active device has a non-empty key/id/name and a known flow.
        for d in &snap.devices {
            assert!(!d.key.is_empty());
            assert!(!d.id.is_empty());
            assert!(!d.name.is_empty());
            assert!(d.active);
        }
        let outs = snap.devices.iter().filter(|d| d.flow == Flow::Output).count();
        eprintln!("outputs={outs} total={} defaults={:?}", snap.devices.len(), snap.defaults);
    }
}
