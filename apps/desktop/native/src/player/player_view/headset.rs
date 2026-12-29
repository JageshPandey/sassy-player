//! Pauses when the headset or speaker in use goes away.
//!
//! Windows moves the sound to the next device by itself. Without a pause a
//! film would suddenly play out loud when a Bluetooth headset is switched off.
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{Context, Task};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            DEVICE_STATE, DEVICE_STATE_ACTIVE, DigitalAudioDisplayDevice, EDataFlow, ERole,
            IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
            MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor, eMultimedia, eRender,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, STGM_READ, StructuredStorage::PropVariantToUInt32,
        },
    },
    core::{HSTRING, PCWSTR, implement},
};

use super::PlayerView;

/// The new device can be announced just before the old one is reported gone.
const HANDOVER: Duration = Duration::from_secs(3);

enum Notice {
    /// The device that now plays the sound, or none.
    Default(Option<String>),
    Gone(String),
    Stop,
}

pub(super) struct Headset {
    notices: Sender<Notice>,
    _losses: Task<()>,
}

impl Drop for Headset {
    fn drop(&mut self) {
        let _ = self.notices.send(Notice::Stop);
    }
}

impl PlayerView {
    pub(super) fn watch_headset(&mut self, cx: &Context<Self>) {
        let (notices, incoming) = channel();
        let (losses, mut lost) = unbounded_channel();
        let events = notices.clone();
        let thread = std::thread::Builder::new()
            .name("headset".into())
            .spawn(move || {
                if let Err(error) = watch(&events, &incoming, &losses) {
                    eprintln!("Sassy Player headset: {error:#}");
                }
            });
        if let Err(error) = thread {
            eprintln!("Sassy Player headset: {error}");
            return;
        }
        self.headset = Some(Headset {
            notices,
            _losses: cx.spawn(async move |view, cx| {
                while lost.recv().await.is_some() {
                    if view.update(cx, |view, cx| view.headset_lost(cx)).is_err() {
                        break;
                    }
                }
            }),
        });
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Device {
    id: String,
    /// A monitor drops its sound for a moment when it changes its picture mode.
    monitor: bool,
}

/// Decides if the device that disappeared was the one in use.
#[derive(Default)]
struct Route {
    current: Option<Device>,
    previous: Option<(Device, Instant)>,
}

impl Route {
    fn moved(&mut self, next: Option<Device>, now: Instant) {
        if next == self.current {
            return;
        }
        if let Some(old) = std::mem::replace(&mut self.current, next) {
            self.previous = Some((old, now));
        }
    }

    fn lost(&mut self, id: &str, now: Instant) -> bool {
        // One device reports several states while it goes away. Count it once.
        if self.current.as_ref().is_some_and(|device| device.id == id) {
            return self.current.take().is_some_and(|device| !device.monitor);
        }
        self.previous
            .take_if(|(device, _)| device.id == id)
            .is_some_and(|(device, at)| !device.monitor && now.duration_since(at) <= HANDOVER)
    }
}

/// Windows calls this on its own threads and must never wait here.
#[implement(IMMNotificationClient)]
struct Listener(Sender<Notice>);

fn text(id: &PCWSTR) -> Option<String> {
    (!id.is_null())
        .then(|| unsafe { id.to_string() }.ok())
        .flatten()
}

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, id: &PCWSTR, state: DEVICE_STATE) -> windows::core::Result<()> {
        if state != DEVICE_STATE_ACTIVE
            && let Some(id) = text(id)
        {
            let _ = self.0.send(Notice::Gone(id));
        }
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, id: &PCWSTR) -> windows::core::Result<()> {
        if let Some(id) = text(id) {
            let _ = self.0.send(Notice::Gone(id));
        }
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        id: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && role == eMultimedia {
            let _ = self.0.send(Notice::Default(text(id)));
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Balances every successful `CoInitializeEx` on this thread.
struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn watch(
    events: &Sender<Notice>,
    incoming: &Receiver<Notice>,
    losses: &UnboundedSender<()>,
) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let _apartment = Apartment;
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let listener: IMMNotificationClient = Listener(events.clone()).into();
    unsafe { devices.RegisterEndpointNotificationCallback(&listener)? };
    let mut route = Route::default();
    route.moved(
        default_id(&devices).map(|id| device(&devices, id)),
        Instant::now(),
    );
    while let Ok(notice) = incoming.recv() {
        match notice {
            Notice::Default(id) => {
                route.moved(id.map(|id| device(&devices, id)), Instant::now());
            }
            Notice::Gone(id) => {
                if route.lost(&id, Instant::now()) && losses.send(()).is_err() {
                    break;
                }
            }
            Notice::Stop => break,
        }
    }
    unsafe { devices.UnregisterEndpointNotificationCallback(&listener)? };
    Ok(())
}

/// A computer without any sound device is fine.
fn default_id(devices: &IMMDeviceEnumerator) -> Option<String> {
    unsafe {
        let id = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?
            .GetId()
            .ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast()));
        text
    }
}

fn device(devices: &IMMDeviceEnumerator, id: String) -> Device {
    let form = || unsafe {
        let store = devices
            .GetDevice(&HSTRING::from(&id))?
            .OpenPropertyStore(STGM_READ)?;
        PropVariantToUInt32(&store.GetValue(&PKEY_AudioEndpoint_FormFactor)?)
    };
    let monitor = form().is_ok_and(|form| form == DigitalAudioDisplayDevice.0 as u32);
    Device { id, monitor }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(id: &str) -> Option<Device> {
        Some(Device {
            id: id.into(),
            monitor: id == "monitor",
        })
    }

    #[test]
    fn losing_the_headset_in_use_pauses_once() {
        let now = Instant::now();
        // The headset is reported gone first, then the speakers take over.
        let mut route = Route::default();
        route.moved(some("headset"), now);
        assert!(route.lost("headset", now));
        route.moved(some("speakers"), now);
        assert!(!route.lost("headset", now));

        // Windows may also announce the speakers first.
        route.moved(some("headset"), now);
        route.moved(some("speakers"), now);
        assert!(route.lost("headset", now));
        assert!(!route.lost("headset", now));
    }

    #[test]
    fn other_devices_and_a_chosen_change_keep_playing() {
        let now = Instant::now();
        let mut route = Route::default();
        route.moved(some("speakers"), now);
        assert!(!route.lost("headset", now));
        // Someone picked the speakers, and switched the headset off later.
        route.moved(some("headset"), now);
        route.moved(some("speakers"), now);
        assert!(!route.lost("headset", now + HANDOVER * 2));
        // A monitor blinks when its picture mode changes.
        route.moved(some("monitor"), now);
        assert!(!route.lost("monitor", now));
    }

    #[test]
    fn windows_accepts_the_listener_and_lets_it_go() {
        let (notices, incoming) = channel();
        let (losses, _lost) = unbounded_channel();
        notices.send(Notice::Stop).unwrap();
        // A build computer may have no sound service at all.
        if let Err(error) = watch(&notices, &incoming, &losses) {
            eprintln!("no sound service: {error:#}");
        }
    }
}
