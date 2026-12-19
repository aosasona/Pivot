//! DirectInput digital and analog consumer used by the desktop router.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    mem::size_of,
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Devices::HumanInterfaceDevice::{
            DI8DEVCLASS_GAMECTRL, DIDATAFORMAT, DIDEVCAPS, DIDEVICEINSTANCEW, DIDEVICEOBJECTDATA,
            DIDEVICEOBJECTINSTANCEW, DIDF_ABSAXIS, DIDFT_AXIS, DIDFT_BUTTON, DIEDFL_ATTACHEDONLY,
            DIENUM_CONTINUE, DIOBJECTDATAFORMAT, DIPH_DEVICE, DIPROPDWORD, DIRECTINPUT_VERSION,
            DISCL_BACKGROUND, DISCL_NONEXCLUSIVE, DirectInput8Create, GUID_Button, IDirectInput8W,
            IDirectInputDevice8W,
        },
        Foundation::{BOOL, HINSTANCE},
        System::{Console::GetConsoleWindow, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::GetDesktopWindow,
    },
    core::{GUID, Interface},
};

const DIRECT_INPUT_BUFFER_SIZE: u32 = 256;
const DIRECT_INPUT_EVENT_BATCH_SIZE: usize = 64;
// dinput.h defines DIPROP_BUFFERSIZE as MAKEDIPROP(1): a sentinel pointer
// whose address is the property ID, rather than a normal GUID value. The
// windows crate exposes a GUID-shaped constant, but passing its address makes
// DirectInput reject the property.
#[allow(clippy::manual_dangling_ptr)]
const DIPROP_BUFFERSIZE_POINTER: *const GUID = 1usize as *const GUID;
#[derive(Clone, Debug)]
pub struct DirectInputDeviceSummary {
    pub index: usize,
    pub device_id: String,
    pub name: String,
    pub product_name: String,
    pub button_count: u32,
    pub axis_count: u32,
    instance_guid: GUID,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectInputButtonEvent {
    pub device_id: String,
    pub device_name: String,
    pub button_id: u32,
    pub pressed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectInputAxisEvent {
    pub device_id: String,
    pub device_name: String,
    pub axis_id: u32,
    pub value: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DirectInputEvent {
    Button(DirectInputButtonEvent),
    Axis(DirectInputAxisEvent),
    Disconnected {
        device_id: String,
        device_name: String,
    },
}

/// Aggregate health counters for one DirectInput monitor.
///
/// These intentionally exclude the input event stream. They are safe to log
/// periodically without exposing the user's control activity.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DirectInputHealthSnapshot {
    pub discovery_scans: u64,
    pub discovery_failures: u64,
    pub device_open_attempts: u64,
    pub device_open_failures: u64,
    pub reader_failures: u64,
    pub reacquisitions: u64,
    pub disconnects: u64,
    pub poll_cycles: u64,
    pub slow_poll_cycles: u64,
    pub maximum_poll_micros: u64,
}

#[derive(Default)]
struct DirectInputHealthCounters {
    discovery_scans: AtomicU64,
    discovery_failures: AtomicU64,
    device_open_attempts: AtomicU64,
    device_open_failures: AtomicU64,
    reader_failures: AtomicU64,
    reacquisitions: AtomicU64,
    disconnects: AtomicU64,
    poll_cycles: AtomicU64,
    slow_poll_cycles: AtomicU64,
    maximum_poll_micros: AtomicU64,
}

impl DirectInputHealthCounters {
    fn snapshot(&self) -> DirectInputHealthSnapshot {
        DirectInputHealthSnapshot {
            discovery_scans: self.discovery_scans.load(Ordering::Relaxed),
            discovery_failures: self.discovery_failures.load(Ordering::Relaxed),
            device_open_attempts: self.device_open_attempts.load(Ordering::Relaxed),
            device_open_failures: self.device_open_failures.load(Ordering::Relaxed),
            reader_failures: self.reader_failures.load(Ordering::Relaxed),
            reacquisitions: self.reacquisitions.load(Ordering::Relaxed),
            disconnects: self.disconnects.load(Ordering::Relaxed),
            poll_cycles: self.poll_cycles.load(Ordering::Relaxed),
            slow_poll_cycles: self.slow_poll_cycles.load(Ordering::Relaxed),
            maximum_poll_micros: self.maximum_poll_micros.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone)]
struct EnumeratedDevice {
    instance_guid: GUID,
    product_guid: GUID,
    name: String,
    product_name: String,
}

pub struct DirectInputButtonReader {
    device: IDirectInputDevice8W,
    // DirectInput retains the selected format for the acquired device. Keep
    // both allocations alive with the reader even though their heap address is
    // stable when this struct moves.
    _data_objects: Vec<DIOBJECTDATAFORMAT>,
    _axis_guids: Box<[GUID]>,
    _data_format: DIDATAFORMAT,
    axis_count: u32,
    health: Arc<DirectInputHealthCounters>,
    pub summary: DirectInputDeviceSummary,
}

pub struct DirectInputButtonMonitor {
    readers: BTreeMap<String, DirectInputButtonReader>,
    // Keep one DirectInput factory for this monitor instead of repeatedly
    // creating native driver objects throughout a racing session.
    direct_input: IDirectInput8W,
    previous: BTreeMap<String, Vec<bool>>,
    previous_axes: BTreeMap<String, Vec<i32>>,
    pending_events: Vec<DirectInputEvent>,
    discovery_updates: mpsc::Receiver<Vec<DirectInputDeviceSummary>>,
    discovery_stop: mpsc::Sender<()>,
    discovery_worker: Option<thread::JoinHandle<()>>,
    health: Arc<DirectInputHealthCounters>,
    expected_devices: Arc<Mutex<BTreeSet<String>>>,
    connected_devices: Arc<Mutex<BTreeSet<String>>>,
}

impl DirectInputButtonReader {
    pub fn open(index: usize) -> Result<Self> {
        let direct_input = create_direct_input()?;
        let health = Arc::new(DirectInputHealthCounters::default());
        let selected = list_devices_with(&direct_input)?
            .into_iter()
            .find(|device| device.index == index)
            .with_context(|| format!("DirectInput controller index {index} is not available"))?;
        Self::open_discovered(&direct_input, selected, health)
    }

    fn open_discovered(
        direct_input: &IDirectInput8W,
        mut selected: DirectInputDeviceSummary,
        health: Arc<DirectInputHealthCounters>,
    ) -> Result<Self> {
        let mut device = None;
        // SAFETY: The instance GUID was copied from a DirectInput enumeration
        // and the output pointer is a valid Option managed by the windows crate.
        unsafe {
            direct_input
                .CreateDevice(&selected.instance_guid, &mut device, None)
                .context("creating the DirectInput device")?
        };
        let device = device.context("DirectInput did not return a controller interface")?;

        let mut capabilities = DIDEVCAPS {
            dwSize: size_of::<DIDEVCAPS>() as u32,
            ..Default::default()
        };
        // SAFETY: capabilities has the required size and remains live.
        unsafe {
            device
                .GetCapabilities(&mut capabilities)
                .context("reading DirectInput capabilities")?
        };
        ensure!(
            capabilities.dwButtons > 0 || capabilities.dwAxes > 0,
            "DirectInput device has no buttons or axes"
        );
        let axis_objects = enumerate_axis_objects(&device)?;
        let axis_guids = axis_objects
            .iter()
            .map(|axis| axis.guid)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let (data_objects, mut data_format) =
            controller_data_format(&axis_objects, &axis_guids, capabilities.dwButtons);
        // SAFETY: data_format points into data_objects, which remains allocated
        // for the lifetime of the reader. Axis objects are read-only and the
        // non-exclusive format contains no force-feedback output objects.
        unsafe {
            device
                .SetDataFormat(&mut data_format)
                .context("setting the DirectInput button format")?;
            let console_window = GetConsoleWindow();
            let window = if console_window.0.is_null() {
                GetDesktopWindow()
            } else {
                console_window
            };
            device
                .SetCooperativeLevel(window, DISCL_BACKGROUND | DISCL_NONEXCLUSIVE)
                .context("setting the DirectInput cooperative level")?;
            let mut buffer_size = DIPROPDWORD {
                diph: windows::Win32::Devices::HumanInterfaceDevice::DIPROPHEADER {
                    dwSize: size_of::<DIPROPDWORD>() as u32,
                    dwHeaderSize: size_of::<
                        windows::Win32::Devices::HumanInterfaceDevice::DIPROPHEADER,
                    >() as u32,
                    dwObj: 0,
                    dwHow: DIPH_DEVICE,
                },
                dwData: DIRECT_INPUT_BUFFER_SIZE,
            };
            device
                .SetProperty(DIPROP_BUFFERSIZE_POINTER, &mut buffer_size.diph)
                .context("enabling the DirectInput event buffer")?;
            device
                .Acquire()
                .context("acquiring the DirectInput device")?;
        }

        Ok(Self {
            device,
            _data_objects: data_objects,
            _axis_guids: axis_guids,
            _data_format: data_format,
            axis_count: axis_objects.len() as u32,
            health,
            summary: {
                selected.button_count = capabilities.dwButtons;
                selected.axis_count = axis_objects.len() as u32;
                selected
            },
        })
    }

    pub fn first_two_buttons(&self) -> Result<[bool; 2]> {
        ensure!(
            self.summary.button_count >= 2,
            "DirectInput device has fewer than two buttons"
        );
        let buttons = self.buttons()?;
        Ok([buttons[0], buttons[1]])
    }

    pub fn buttons(&self) -> Result<Vec<bool>> {
        Ok(self.state()?.0)
    }

    pub fn axes(&self) -> Result<Vec<i32>> {
        Ok(self.state()?.1)
    }

    fn state(&self) -> Result<(Vec<bool>, Vec<i32>)> {
        let button_count = self.summary.button_count.min(128) as usize;
        let axis_count = self.axis_count as usize;
        let state_size = axis_count * size_of::<i32>() + button_count;
        let mut state = vec![0_u8; state_size];
        // SAFETY: the device uses the matching combined data format created at
        // open and state is exactly its advertised size.
        unsafe {
            let _ = self.device.Poll();
            if self
                .device
                .GetDeviceState(state_size as u32, state.as_mut_ptr().cast())
                .is_err()
            {
                self.health.reacquisitions.fetch_add(1, Ordering::Relaxed);
                self.device
                    .Acquire()
                    .context("reacquiring the DirectInput device")?;
                let _ = self.device.Poll();
                self.device
                    .GetDeviceState(state_size as u32, state.as_mut_ptr().cast())
                    .context("reading DirectInput joystick state")?;
            }
        }
        let axis_bytes = axis_count * size_of::<i32>();
        let axes = state[..axis_bytes]
            .chunks_exact(size_of::<i32>())
            .map(|bytes| i32::from_ne_bytes(bytes.try_into().expect("axis chunk is four bytes")))
            .collect();
        let buttons = state[axis_bytes..]
            .iter()
            .map(|value| value & 0x80 != 0)
            .collect();
        Ok((buttons, axes))
    }

    fn buffered_events(&self) -> Result<Vec<BufferedControlEvent>> {
        let mut events = Vec::new();
        loop {
            let mut batch = [DIDEVICEOBJECTDATA::default(); DIRECT_INPUT_EVENT_BATCH_SIZE];
            let mut count = batch.len() as u32;
            // SAFETY: the device is configured for buffered input, batch is a
            // writable array of the advertised element size, and count points
            // to the number of available entries on return.
            let read = unsafe {
                let _ = self.device.Poll();
                self.device.GetDeviceData(
                    size_of::<DIDEVICEOBJECTDATA>() as u32,
                    batch.as_mut_ptr(),
                    &mut count,
                    0,
                )
            };
            if read.is_err() {
                // Input can be lost while Windows re-enumerates a controller.
                // Reacquire once and let the final state snapshot reconcile
                // any transition that was not retained by DirectInput.
                unsafe {
                    self.health.reacquisitions.fetch_add(1, Ordering::Relaxed);
                    self.device
                        .Acquire()
                        .context("reacquiring the DirectInput device")?;
                }
                break;
            }
            for event in &batch[..count as usize] {
                let axis_bytes = self.axis_count * size_of::<i32>() as u32;
                if event.dwOfs < axis_bytes && event.dwOfs % 4 == 0 {
                    events.push(BufferedControlEvent::Axis(
                        (event.dwOfs / 4) as usize,
                        event.dwData as i32,
                    ));
                } else if event.dwOfs >= axis_bytes {
                    let button_index = event.dwOfs - axis_bytes;
                    if button_index < self.summary.button_count.min(128) {
                        events.push(BufferedControlEvent::Button(
                            button_index as usize,
                            event.dwData & 0x80 != 0,
                        ));
                    }
                }
            }
            if count < batch.len() as u32 {
                break;
            }
        }
        Ok(events)
    }
}

enum BufferedControlEvent {
    Button(usize, bool),
    Axis(usize, i32),
}

impl DirectInputButtonMonitor {
    pub fn new() -> Result<Self> {
        Self::new_with_expected_devices(std::iter::empty())
    }

    /// Starts a monitor whose background discovery becomes dormant as soon as
    /// every required hardware ID is present. This avoids repeatedly entering
    /// vendor DirectInput providers during a racing session.
    pub fn new_with_expected_devices(
        expected_devices: impl IntoIterator<Item = String>,
    ) -> Result<Self> {
        let direct_input = create_direct_input()?;
        let initial_devices = list_devices_with(&direct_input)?;
        let health = Arc::new(DirectInputHealthCounters::default());
        let expected_devices = Arc::new(Mutex::new(
            expected_devices.into_iter().collect::<BTreeSet<_>>(),
        ));
        let connected_devices = Arc::new(Mutex::new(BTreeSet::new()));
        let (updates_tx, updates_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let discovery_health = Arc::clone(&health);
        let discovery_expected = Arc::clone(&expected_devices);
        let discovery_connected = Arc::clone(&connected_devices);
        let discovery_worker = thread::spawn(move || {
            let Ok(direct_input) = create_direct_input() else {
                discovery_health
                    .discovery_failures
                    .fetch_add(1, Ordering::Relaxed);
                return;
            };
            loop {
                match stop_rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                let should_scan = discovery_expected
                    .lock()
                    .ok()
                    .zip(discovery_connected.lock().ok())
                    .is_some_and(|(expected, connected)| {
                        connected.is_empty() || !expected.is_subset(&connected)
                    });
                if !should_scan {
                    continue;
                }
                // Enumeration already reports stable instance/product IDs and
                // names. Do not CreateDevice/GetCapabilities on every scan:
                // vendor DirectInput providers can allocate native FFB state
                // even though Pivot only consumes controls.
                discovery_health
                    .discovery_scans
                    .fetch_add(1, Ordering::Relaxed);
                match list_device_identities(&direct_input) {
                    Ok(devices) => {
                        if updates_tx.send(devices).is_err() {
                            break;
                        }
                    }
                    Err(_) => {
                        discovery_health
                            .discovery_failures
                            .fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        });
        let mut monitor = Self {
            readers: BTreeMap::new(),
            direct_input,
            previous: BTreeMap::new(),
            previous_axes: BTreeMap::new(),
            pending_events: Vec::new(),
            discovery_updates: updates_rx,
            discovery_stop: stop_tx,
            discovery_worker: Some(discovery_worker),
            health,
            expected_devices,
            connected_devices,
        };
        monitor.apply_discovered_devices(initial_devices)?;
        Ok(monitor)
    }

    pub fn poll(&mut self) -> Result<Vec<DirectInputButtonEvent>> {
        Ok(self
            .poll_controls()?
            .into_iter()
            .filter_map(|event| match event {
                DirectInputEvent::Button(event) => Some(event),
                DirectInputEvent::Axis(_) | DirectInputEvent::Disconnected { .. } => None,
            })
            .collect())
    }

    pub fn poll_controls(&mut self) -> Result<Vec<DirectInputEvent>> {
        let started = Instant::now();
        self.health.poll_cycles.fetch_add(1, Ordering::Relaxed);
        if let Some(devices) = self.discovery_updates.try_iter().last() {
            // Discovery runs away from this latency-sensitive polling path.
            // A newly attached device that cannot yet be opened is retried on
            // the next discovery pass without stopping existing routing.
            let _ = self.apply_discovered_devices(devices);
        }
        let mut events = std::mem::take(&mut self.pending_events);
        let mut failed = Vec::new();
        for (device_id, reader) in &self.readers {
            let buffered = match reader.buffered_events() {
                Ok(buffered) => buffered,
                Err(_) => {
                    self.health.reader_failures.fetch_add(1, Ordering::Relaxed);
                    failed.push(device_id.clone());
                    continue;
                }
            };
            let previous = self.previous.entry(device_id.clone()).or_default();
            let previous_axes = self.previous_axes.entry(device_id.clone()).or_default();
            for event in buffered {
                match event {
                    BufferedControlEvent::Button(index, pressed) => {
                        let Some(was_pressed) = previous.get_mut(index) else {
                            continue;
                        };
                        if pressed != *was_pressed {
                            events.push(DirectInputEvent::Button(DirectInputButtonEvent {
                                device_id: device_id.clone(),
                                device_name: reader.summary.product_name.clone(),
                                button_id: index as u32 + 1,
                                pressed,
                            }));
                            *was_pressed = pressed;
                        }
                    }
                    BufferedControlEvent::Axis(index, value) => {
                        let Some(previous) = previous_axes.get_mut(index) else {
                            continue;
                        };
                        if value != *previous {
                            events.push(DirectInputEvent::Axis(DirectInputAxisEvent {
                                device_id: device_id.clone(),
                                device_name: reader.summary.product_name.clone(),
                                axis_id: index as u32 + 1,
                                value,
                            }));
                            *previous = value;
                        }
                    }
                }
            }

            // A state snapshot recovers cleanly after acquisition loss or the
            // unlikely event-buffer overflow. Buffered press/release pairs are
            // emitted first, so short inputs are not erased by this snapshot.
            let (buttons, axes) = match reader.state() {
                Ok(state) => state,
                Err(_) => {
                    self.health.reader_failures.fetch_add(1, Ordering::Relaxed);
                    failed.push(device_id.clone());
                    continue;
                }
            };
            for (index, (pressed, was_pressed)) in
                buttons.iter().zip(previous.iter_mut()).enumerate()
            {
                if pressed != was_pressed {
                    events.push(DirectInputEvent::Button(DirectInputButtonEvent {
                        device_id: device_id.clone(),
                        device_name: reader.summary.product_name.clone(),
                        button_id: index as u32 + 1,
                        pressed: *pressed,
                    }));
                    *was_pressed = *pressed;
                }
            }
            for (index, (value, previous)) in axes.iter().zip(previous_axes.iter_mut()).enumerate()
            {
                if value != previous {
                    events.push(DirectInputEvent::Axis(DirectInputAxisEvent {
                        device_id: device_id.clone(),
                        device_name: reader.summary.product_name.clone(),
                        axis_id: index as u32 + 1,
                        value: *value,
                    }));
                    *previous = *value;
                }
            }
        }
        for device_id in failed {
            self.release_and_remove(&device_id, &mut events);
        }
        let elapsed_micros = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        self.health
            .maximum_poll_micros
            .fetch_max(elapsed_micros, Ordering::Relaxed);
        if elapsed_micros >= 10_000 {
            self.health.slow_poll_cycles.fetch_add(1, Ordering::Relaxed);
        }
        Ok(events)
    }

    pub fn health_snapshot(&self) -> DirectInputHealthSnapshot {
        self.health.snapshot()
    }

    pub fn set_expected_devices(&self, devices: impl IntoIterator<Item = String>) {
        if let Ok(mut expected) = self.expected_devices.lock() {
            *expected = devices.into_iter().collect();
        }
    }

    pub fn device_summaries(&self) -> Vec<DirectInputDeviceSummary> {
        self.readers
            .values()
            .map(|reader| reader.summary.clone())
            .collect()
    }

    fn apply_discovered_devices(&mut self, devices: Vec<DirectInputDeviceSummary>) -> Result<()> {
        // Enumeration is advisory for additions. A single incomplete scan
        // must not tear down a healthy reader during a race. Actual read loss
        // below is authoritative for removal and releases held outputs.
        let mut first_error = None;
        for device in devices {
            if self.readers.contains_key(&device.device_id) {
                continue;
            }
            let device_id = device.device_id.clone();
            self.health
                .device_open_attempts
                .fetch_add(1, Ordering::Relaxed);
            // A controller that is disappearing can remain in DirectInput's
            // enumeration briefly while refusing acquisition. Do not let that
            // one device prevent every later controller from reconnecting.
            let reader = match DirectInputButtonReader::open_discovered(
                &self.direct_input,
                device,
                Arc::clone(&self.health),
            ) {
                Ok(reader) => reader,
                Err(error) => {
                    self.health
                        .device_open_failures
                        .fetch_add(1, Ordering::Relaxed);
                    first_error.get_or_insert(error);
                    continue;
                }
            };
            let (buttons, axes) = match reader.state() {
                Ok(state) => state,
                Err(error) => {
                    first_error.get_or_insert(error);
                    continue;
                }
            };
            self.previous.insert(device_id.clone(), buttons);
            self.previous_axes.insert(device_id.clone(), axes);
            self.readers.insert(device_id, reader);
        }
        self.refresh_connected_devices();
        if self.readers.is_empty()
            && let Some(error) = first_error
        {
            return Err(error);
        }
        Ok(())
    }

    fn release_and_remove(&mut self, device_id: &str, events: &mut Vec<DirectInputEvent>) {
        self.health.disconnects.fetch_add(1, Ordering::Relaxed);
        let name = self
            .readers
            .get(device_id)
            .map(|reader| reader.summary.product_name.clone())
            .unwrap_or_else(|| "Disconnected controller".to_owned());
        if let Some(previous) = self.previous.remove(device_id) {
            for (index, pressed) in previous.into_iter().enumerate() {
                if pressed {
                    events.push(DirectInputEvent::Button(DirectInputButtonEvent {
                        device_id: device_id.to_owned(),
                        device_name: name.clone(),
                        button_id: index as u32 + 1,
                        pressed: false,
                    }));
                }
            }
        }
        self.previous_axes.remove(device_id);
        events.push(DirectInputEvent::Disconnected {
            device_id: device_id.to_owned(),
            device_name: name,
        });
        self.readers.remove(device_id);
        self.refresh_connected_devices();
    }

    fn refresh_connected_devices(&self) {
        if let Ok(mut connected) = self.connected_devices.lock() {
            connected.clear();
            connected.extend(self.readers.keys().cloned());
        }
    }
}

impl Drop for DirectInputButtonMonitor {
    fn drop(&mut self) {
        let _ = self.discovery_stop.send(());
        if let Some(worker) = self.discovery_worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for DirectInputButtonReader {
    fn drop(&mut self) {
        // SAFETY: Unacquire is safe for an acquired or already-lost device.
        let _ = unsafe { self.device.Unacquire() };
    }
}

pub fn list_devices() -> Result<Vec<DirectInputDeviceSummary>> {
    let direct_input = create_direct_input()?;
    list_devices_with(&direct_input)
}

fn list_devices_with(direct_input: &IDirectInput8W) -> Result<Vec<DirectInputDeviceSummary>> {
    Ok(enumerate_devices(direct_input)?
        .into_iter()
        .enumerate()
        // A stale controller can remain enumerable while refusing CreateDevice
        // or GetCapabilities. Keep every other controller discoverable so one
        // bad USB endpoint cannot strand unrelated wheel inputs.
        .filter_map(|(index, item)| summarize_device(direct_input, index, item).ok())
        .collect())
}

fn list_device_identities(direct_input: &IDirectInput8W) -> Result<Vec<DirectInputDeviceSummary>> {
    Ok(enumerate_devices(direct_input)?
        .into_iter()
        .enumerate()
        .map(|(index, item)| DirectInputDeviceSummary {
            index,
            device_id: product_id(&item.product_guid),
            name: item.name,
            product_name: item.product_name,
            button_count: 0,
            axis_count: 0,
            instance_guid: item.instance_guid,
        })
        .collect())
}

fn summarize_device(
    direct_input: &IDirectInput8W,
    index: usize,
    item: EnumeratedDevice,
) -> Result<DirectInputDeviceSummary> {
    let mut device = None;
    // SAFETY: The GUID came from this DirectInput enumeration.
    unsafe { direct_input.CreateDevice(&item.instance_guid, &mut device, None)? };
    let device = device.context("DirectInput did not return a controller interface")?;
    let mut capabilities = DIDEVCAPS {
        dwSize: size_of::<DIDEVCAPS>() as u32,
        ..Default::default()
    };
    // SAFETY: capabilities has the required size and remains live.
    unsafe { device.GetCapabilities(&mut capabilities)? };
    Ok(DirectInputDeviceSummary {
        index,
        device_id: product_id(&item.product_guid),
        name: item.name,
        product_name: item.product_name,
        button_count: capabilities.dwButtons,
        axis_count: capabilities.dwAxes,
        instance_guid: item.instance_guid,
    })
}

fn product_id(guid: &GUID) -> String {
    let vendor_id = guid.data1 as u16;
    let product_id = (guid.data1 >> 16) as u16;
    format!("hid:{vendor_id:04x}:{product_id:04x}")
}

#[derive(Clone)]
struct AxisObject {
    guid: GUID,
    object_type: u32,
}

fn controller_data_format(
    axis_objects: &[AxisObject],
    axis_guids: &[GUID],
    button_count: u32,
) -> (Vec<DIOBJECTDATAFORMAT>, DIDATAFORMAT) {
    let button_count = button_count.min(128);
    let axis_bytes = axis_objects.len() as u32 * size_of::<i32>() as u32;
    let mut objects = axis_objects
        .iter()
        .zip(axis_guids)
        .enumerate()
        .map(|(index, (axis, guid))| DIOBJECTDATAFORMAT {
            pguid: guid,
            dwOfs: index as u32 * 4,
            dwType: axis.object_type,
            dwFlags: 0,
        })
        .chain((0..button_count).map(|index| DIOBJECTDATAFORMAT {
            pguid: &GUID_Button,
            dwOfs: axis_bytes + index,
            dwType: DIDFT_BUTTON | (index << 8),
            dwFlags: 0,
        }))
        .collect::<Vec<_>>();
    let format = DIDATAFORMAT {
        dwSize: size_of::<DIDATAFORMAT>() as u32,
        dwObjSize: size_of::<DIOBJECTDATAFORMAT>() as u32,
        dwFlags: DIDF_ABSAXIS,
        dwDataSize: axis_bytes + button_count,
        dwNumObjs: objects.len() as u32,
        rgodf: objects.as_mut_ptr(),
    };
    (objects, format)
}

fn enumerate_axis_objects(device: &IDirectInputDevice8W) -> Result<Vec<AxisObject>> {
    let mut objects = Vec::new();
    unsafe {
        device.EnumObjects(
            Some(enumerate_axis_callback),
            (&mut objects as *mut Vec<AxisObject>).cast(),
            DIDFT_AXIS,
        )?;
    }
    Ok(objects)
}

unsafe extern "system" fn enumerate_axis_callback(
    instance: *mut DIDEVICEOBJECTINSTANCEW,
    context: *mut c_void,
) -> BOOL {
    let instance = unsafe { &*instance };
    let objects = unsafe { &mut *context.cast::<Vec<AxisObject>>() };
    objects.push(AxisObject {
        guid: instance.guidType,
        object_type: instance.dwType,
    });
    BOOL(DIENUM_CONTINUE as i32)
}

fn create_direct_input() -> Result<IDirectInput8W> {
    // SAFETY: No borrowed module-name pointer is supplied.
    let module = unsafe { GetModuleHandleW(None)? };
    let mut raw = ptr::null_mut();
    // SAFETY: raw is a valid COM output pointer and IID requests IDirectInput8W.
    unsafe {
        DirectInput8Create(
            HINSTANCE(module.0),
            DIRECTINPUT_VERSION,
            &IDirectInput8W::IID,
            &mut raw,
            None,
        )?;
        ensure!(!raw.is_null(), "DirectInput returned a null interface");
        Ok(IDirectInput8W::from_raw(raw))
    }
}

fn enumerate_devices(direct_input: &IDirectInput8W) -> Result<Vec<EnumeratedDevice>> {
    let mut devices = Vec::<EnumeratedDevice>::new();
    // SAFETY: callback_context points to devices for the duration of the
    // synchronous enumeration and the callback copies every instance.
    unsafe {
        direct_input.EnumDevices(
            DI8DEVCLASS_GAMECTRL,
            Some(enumerate_callback),
            (&mut devices as *mut Vec<EnumeratedDevice>).cast(),
            DIEDFL_ATTACHEDONLY,
        )?;
    }
    Ok(devices)
}

unsafe extern "system" fn enumerate_callback(
    instance: *mut DIDEVICEINSTANCEW,
    context: *mut c_void,
) -> BOOL {
    // SAFETY: DirectInput supplies a valid instance, and enumerate_devices
    // supplies a live Vec as context for this synchronous callback.
    let instance = unsafe { &*instance };
    let devices = unsafe { &mut *context.cast::<Vec<EnumeratedDevice>>() };
    devices.push(EnumeratedDevice {
        instance_guid: instance.guidInstance,
        product_guid: instance.guidProduct,
        name: wide_string(&instance.tszInstanceName),
        product_name: wide_string(&instance.tszProductName),
    });
    BOOL(DIENUM_CONTINUE as i32)
}

fn wide_string(value: &[u16]) -> String {
    let length = value
        .iter()
        .position(|character| *character == 0)
        .unwrap_or(value.len());
    String::from_utf16_lossy(&value[..length])
}
