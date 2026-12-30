//! What only Windows itself can tell: a report that has to be fetched, the battery field a device describes, and what is known
//! about whatever is connected by Bluetooth.

use crate::{Reading, bluetooth::Node};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_Get_Device_IDW, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CM_Get_Parent, CM_Locate_DevNodeW, CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_Register_Notification,
            CR_SUCCESS, HCMNOTIFICATION,
        },
        HumanInterfaceDevice::{
            HIDP_CAPS, HIDP_REPORT_TYPE, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetFeature, HidD_GetHidGuid, HidD_GetInputReport, HidD_GetPreparsedData, HidP_Feature, HidP_GetCaps,
            HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, HidP_MaxUsageListLength, PHIDP_PREPARSED_DATA,
        },
    },
    Foundation::{CloseHandle, DEVPROPKEY, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{
        LibraryLoader::GetModuleHandleW,
        Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification},
    },
    UI::{
        Input::{GetRawInputData, GetRawInputDeviceInfoW, GetRegisteredRawInputDevices, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_HEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RIDI_DEVICENAME, RegisterRawInputDevices},
        WindowsAndMessaging::{CreateWindowExW, DEVICE_NOTIFY_CALLBACK, DefWindowProcW, DestroyWindow, GetMessageW, HWND_MESSAGE, MSG, PBT_APMRESUMEAUTOMATIC, SetTimer, WM_INPUT, WM_TIMER},
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Says so when something was plugged in or out, and when the PC has woken up. Nothing runs in between. It's said on a thread of Windows'
/// own, which mustn't be kept, and for as long as the program runs. Gives back whether Windows agreed to each.
pub fn when_stirred(tell: impl Fn() + Send + Sync + 'static) -> [bool; 2] {
    type Tell = Box<dyn Fn() + Send + Sync>;
    unsafe extern "system" fn plugged(_: HCMNOTIFICATION, tell: *const c_void, what: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
        if matches!(what, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL | CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL) {
            // SAFETY: it's the one from below, which is never given back.
            unsafe { (*tell.cast::<Tell>())() };
        }
        0
    }
    unsafe extern "system" fn woken(tell: *const c_void, what: u32, _: *const c_void) -> u32 {
        if what == PBT_APMRESUMEAUTOMATIC {
            // SAFETY: as above.
            unsafe { (*tell.cast::<Tell>())() };
        }
        0
    }
    let tell: *mut Tell = Box::into_raw(Box::new(Box::new(tell)));
    let mut filter = CM_NOTIFY_FILTER { cbSize: size_of::<CM_NOTIFY_FILTER>() as u32, ..Default::default() };
    let (mut listening, mut sleeping) = (Default::default(), null_mut());
    let mut asked = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(woken), Context: tell.cast() };
    // SAFETY: both are copied before this comes back, and `tell` stays.
    unsafe {
        HidD_GetHidGuid(&mut filter.u.DeviceInterface.ClassGuid);
        [
            CM_Register_Notification(&filter, tell.cast(), Some(plugged), &mut listening) == CR_SUCCESS,
            PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, (&raw mut asked).cast(), &mut sleeping) == 0,
        ]
    }
}

struct Open(HANDLE);

impl Open {
    /// Windows keeps mice and keyboards to itself, but still answers questions about them.
    fn new(path: &str) -> Result<Self, String> {
        let path = wide(path);
        for access in [GENERIC_READ | GENERIC_WRITE, 0] {
            // SAFETY: the path ends in a nought and outlives the call.
            let handle = unsafe { CreateFileW(path.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
            if handle != INVALID_HANDLE_VALUE {
                return Ok(Self(handle));
            }
        }
        Err(std::io::Error::last_os_error().to_string())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it was opened by `new` and is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

/// An input report that's asked for by its number.
pub fn fetch(path: &str, number: u8, long: usize) -> Result<Vec<u8>, String> {
    let device = Open::new(path)?;
    let mut report = vec![0u8; long];
    report[0] = number;
    // SAFETY: the buffer is as long as it's said to be.
    let came = unsafe { HidD_GetInputReport(device.0, report.as_mut_ptr().cast(), long as u32) };
    if came { Ok(report) } else { Err(std::io::Error::last_os_error().to_string()) }
}

struct Described(PHIDP_PREPARSED_DATA);

impl Drop for Described {
    fn drop(&mut self) {
        // SAFETY: it came from HidD_GetPreparsedData and is given back only here.
        unsafe { HidD_FreePreparsedData(self.0) };
    }
}

/// The battery field that the USB standard has for this, if the device describes one.
pub fn described(path: &str) -> Option<Reading> {
    let device = Open::new(path).ok()?;
    let mut told: PHIDP_PREPARSED_DATA = 0;
    // SAFETY: the handle is open, and `told` is given back when this is done.
    if !unsafe { HidD_GetPreparsedData(device.0, &mut told) } {
        return None;
    }
    let told = Described(told);
    let mut caps = HIDP_CAPS::default();
    // SAFETY: plain values are written into `caps`.
    if unsafe { HidP_GetCaps(told.0, &mut caps) } != HIDP_STATUS_SUCCESS {
        return None;
    }
    [(HidP_Feature, caps.NumberFeatureValueCaps, caps.FeatureReportByteLength), (HidP_Input, caps.NumberInputValueCaps, caps.InputReportByteLength)]
        .into_iter()
        .filter(|(_, fields, long)| *fields > 0 && *long > 0)
        .find_map(|(kind, fields, long)| field(&device, &told, kind, fields, long.into()))
}

fn field(device: &Open, told: &Described, kind: HIDP_REPORT_TYPE, mut count: u16, long: usize) -> Option<Reading> {
    let mut fields = vec![HIDP_VALUE_CAPS::default(); count.into()];
    // SAFETY: there's room for as many as `count` says.
    if unsafe { HidP_GetValueCaps(kind, fields.as_mut_ptr(), &mut count, told.0) } != HIDP_STATUS_SUCCESS {
        return None;
    }
    fields.truncate(count.into());
    for field in &fields {
        // SAFETY: both kinds begin with the usage.
        let usage = unsafe { field.Anonymous.NotRange.Usage };
        if !matches!((field.UsagePage, usage), (0x06, 0x20) | (0x85, 0x65 | 0x66)) {
            continue;
        }
        let mut report = vec![0u8; long];
        report[0] = field.ReportID;
        // SAFETY: the buffer is as long as it's said to be.
        let came = unsafe {
            if kind == HidP_Feature { HidD_GetFeature(device.0, report.as_mut_ptr().cast(), long as u32) } else { HidD_GetInputReport(device.0, report.as_mut_ptr().cast(), long as u32) }
        };
        let mut value = 0;
        // SAFETY: the report is one that this description belongs to.
        if !came || unsafe { HidP_GetUsageValue(kind, field.UsagePage, field.LinkCollection, usage, &mut value, told.0, report.as_ptr(), long as u32) } != HIDP_STATUS_SUCCESS {
            continue;
        }
        if let Some(percent) = crate::standard::scaled(value, field.LogicalMin, field.LogicalMax) {
            return Some(Reading::Level { percent, charging: charging(told, kind, &report) });
        }
    }
    None
}

/// The flag for it beside the level, on the page for batteries.
fn charging(told: &Described, kind: HIDP_REPORT_TYPE, report: &[u8]) -> bool {
    // SAFETY: only reads the description.
    let most = unsafe { HidP_MaxUsageListLength(kind, 0x85, told.0) };
    let (mut on, mut count) = (vec![0u16; most as usize], most);
    let mut report = report.to_vec();
    // SAFETY: there's room for as many as `count` says.
    most > 0 && unsafe { HidP_GetUsages(kind, 0x85, 0, on.as_mut_ptr(), &mut count, told.0, report.as_mut_ptr(), report.len() as u32) } == HIDP_STATUS_SUCCESS && on[..count as usize].contains(&0x44)
}

const fn key(a: u32, b: u16, c: u16, d: [u8; 8], pid: u32) -> DEVPROPKEY {
    DEVPROPKEY { fmtid: windows_sys::core::GUID { data1: a, data2: b, data3: c, data4: d }, pid }
}

/// What the Bluetooth page in Windows' settings shows as well.
const BATTERY: DEVPROPKEY = key(0x104EA319, 0x6EE2, 0x4701, [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5], 2);
const CONNECTED: DEVPROPKEY = key(0x83DA6326, 0x97A6, 0x4088, [0x94, 0x53, 0xA1, 0x92, 0x3F, 0x57, 0x3B, 0x29], 15);
const CLASS: DEVPROPKEY = key(0x2BD67D8B, 0x8BEB, 0x48D5, [0x87, 0xE0, 0x6C, 0xDA, 0x34, 0x28, 0x04, 0x0A], 10);
const CATEGORY: DEVPROPKEY = key(0x78C34FC8, 0x104A, 0x4ACA, [0x9E, 0xA4, 0x52, 0x4D, 0x52, 0x99, 0x6E, 0x57], 90);
const NAME: DEVPROPKEY = key(0xA45C254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0], 14);

fn property(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let (mut kind, mut buffer, mut long) = (0, [0u8; 512], 512);
    // SAFETY: the buffer is as long as it's said to be.
    (unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, buffer.as_mut_ptr(), &mut long, 0) } == CR_SUCCESS).then(|| buffer[..long as usize].to_vec())
}

/// Up to the first nought.
fn text(bytes: Vec<u8>) -> String {
    let letters: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes(*two)).take_while(|letter| *letter != 0).collect();
    String::from_utf16_lossy(&letters)
}

/// The controllers that games see the way they see an Xbox one, and what Windows knows of their batteries.
pub fn slots() -> Vec<crate::controller::Slot> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    /// The usual twenty bytes about what it can do, and then what only this one tells.
    #[repr(C)]
    #[derive(Default)]
    struct More {
        usual: [u16; 10],
        maker: u16,
        product: u16,
        version: u16,
        spare: u16,
        rest: u32,
    }
    type Battery = unsafe extern "system" fn(u32, u8, *mut [u8; 2]) -> u32;
    type About = unsafe extern "system" fn(u32, u32, u32, *mut More) -> u32;
    static FOUND: std::sync::OnceLock<Option<(Battery, Option<About>)>> = std::sync::OnceLock::new();
    // Not every Windows has it, and Charge starts all the same.
    let found = FOUND.get_or_init(|| {
        // SAFETY: the names end in a nought, it's never let go of again, and both are what Windows has there.
        unsafe {
            let library = LoadLibraryExW(wide("xinput1_4.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if library.is_null() {
                return None;
            }
            let battery = GetProcAddress(library, c"XInputGetBatteryInformation".as_ptr().cast())?;
            // It has no name, only a number.
            let about = GetProcAddress(library, 108 as *const u8);
            Some((std::mem::transmute::<unsafe extern "system" fn() -> isize, Battery>(battery), about.map(|about| std::mem::transmute::<unsafe extern "system" fn() -> isize, About>(about))))
        }
    });
    let Some((battery, about)) = found else { return Vec::new() };
    let one = |at: u32| {
        let (mut state, mut more) = ([0u8; 2], More::default());
        // SAFETY: both have the size that's written.
        unsafe {
            if battery(at, 0, &mut state) != 0 || state[0] == 0 {
                return None;
            }
            if about.is_none_or(|about| about(1, at, 0, &mut more) != 0) {
                more = More::default();
            }
        }
        Some(crate::controller::Slot { maker: more.maker, product: more.product, kind: state[0], level: state[1] })
    };
    (0..4).filter_map(one).collect()
}

/// How many seconds the clock on the wall is ahead of the one that counts from 1970.
pub fn east() -> i64 {
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::{SystemInformation::{GetLocalTime, GetSystemTime}, Time::SystemTimeToFileTime},
    };
    let seconds = |read: unsafe extern "system" fn(*mut SYSTEMTIME)| {
        let (mut time, mut file) = (SYSTEMTIME::default(), FILETIME::default());
        // SAFETY: both are written into what's given.
        unsafe {
            read(&mut time);
            SystemTimeToFileTime(&time, &mut file);
        }
        ((u64::from(file.dwHighDateTime) << 32 | u64::from(file.dwLowDateTime)) / 10_000_000) as i64
    };
    // A moment goes by between the two, and it's always whole quarters of an hour.
    ((seconds(GetLocalTime) - seconds(GetSystemTime)) as f64 / 900.0).round() as i64 * 900
}

/// The paths of all that's plugged in, one after the other, each with a nought at its end. `None` if Windows won't say.
pub fn plugged() -> Option<Vec<u16>> {
    let (mut class, mut long) = (windows_sys::core::GUID::default(), 0);
    // SAFETY: the number is written into `class`, and the list gets as much room as was asked for.
    unsafe {
        HidD_GetHidGuid(&mut class);
        if CM_Get_Device_Interface_List_SizeW(&mut long, &class, null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return None;
        }
        let mut list = vec![0u16; long as usize];
        // One that's plugged in right now may need more room than there is, and then it's said the next time.
        (CM_Get_Device_Interface_ListW(&class, null(), list.as_mut_ptr(), long, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) == CR_SUCCESS).then_some(list)
    }
}

/// Everything Windows has listed for Bluetooth devices, also those that are off just now.
pub fn bluetooth() -> Vec<Node> {
    let mut nodes = Vec::new();
    for group in ["BTHENUM", "BTHLE", "BTHLEDEVICE"] {
        let (group, how) = (wide(group), CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT);
        let mut long = 0;
        // SAFETY: the name ends in a nought, and the list gets as much room as was asked for.
        let list = unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut long, group.as_ptr(), how) != CR_SUCCESS || long < 2 {
                continue;
            }
            let mut list = vec![0u16; long as usize];
            if CM_Get_Device_ID_ListW(group.as_ptr(), list.as_mut_ptr(), long, how) != CR_SUCCESS {
                continue;
            }
            list
        };
        for id in list.split(|letter| *letter == 0).filter(|id| !id.is_empty()) {
            let (mut node, ended) = (0, [id, &[0]].concat());
            // SAFETY: the name ends in a nought.
            if unsafe { CM_Locate_DevNodeW(&mut node, ended.as_ptr(), 0) } != CR_SUCCESS {
                continue;
            }
            nodes.push(Node {
                id: String::from_utf16_lossy(id),
                name: property(node, &NAME).map(text).unwrap_or_default(),
                percent: property(node, &BATTERY).and_then(|b| b.first().copied()).filter(|p| *p <= 100),
                connected: property(node, &CONNECTED).and_then(|b| b.first().map(|b| *b != 0)),
                class: property(node, &CLASS).and_then(|b| Some(u32::from_le_bytes(b.first_chunk().copied()?))),
                category: property(node, &CATEGORY).map(text).unwrap_or_default(),
            });
        }
    }
    nodes
}

/// What this belongs to in Windows' list of devices, the nearest first.
pub fn above(id: &str) -> Vec<String> {
    let (mut node, mut all) = (0, Vec::new());
    // SAFETY: the name ends in a nought.
    if unsafe { CM_Locate_DevNodeW(&mut node, wide(id).as_ptr(), 0) } != CR_SUCCESS {
        return all;
    }
    for _ in 0..4 {
        let (mut parent, mut name) = (0, [0u16; 256]);
        // SAFETY: the buffer is as long as it's said to be.
        if unsafe { CM_Get_Parent(&mut parent, node, 0) } != CR_SUCCESS || unsafe { CM_Get_Device_IDW(parent, name.as_mut_ptr(), name.len() as u32, 0) } != CR_SUCCESS {
            break;
        }
        all.push(String::from_utf16_lossy(name.split(|letter| *letter == 0).next().unwrap_or_default()));
        node = parent;
    }
    all
}

/// Waits a few seconds for any mouse to move, and gives back what Windows calls that one.
pub fn moved() -> Option<String> {
    const LONG: u32 = 5000;
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    let mice = |target: HWND, how: u32| RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: how, hwndTarget: target };
    // SAFETY: the window is made, used and taken down on this one thread, and every buffer is as long as it's said to be.
    unsafe {
        let window = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        if window.is_null() {
            return None;
        }
        // A program has only one place for this, and the window library may be using it. That's put back afterwards.
        let mut many = 8;
        let mut before = [RAWINPUTDEVICE::default(); 8];
        let count = GetRegisteredRawInputDevices(before.as_mut_ptr(), &mut many, size);
        let old = before.iter().take(if count == u32::MAX { 0 } else { count as usize }).find(|one| (one.usUsagePage, one.usUsage) == (1, 2)).copied();
        let mut name = None;
        if RegisterRawInputDevices(&mice(window, RIDEV_INPUTSINK), 1, size) != 0 {
            SetTimer(window, 1, LONG, None);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, window, 0, 0) > 0 {
                if message.message == WM_INPUT && name.is_none() {
                    // Only who it's from, and not what was done with it.
                    let (mut from, mut long) = (RAWINPUTHEADER::default(), size_of::<RAWINPUTHEADER>() as u32);
                    let came = GetRawInputData(message.lParam as HRAWINPUT, RID_HEADER, (&raw mut from).cast(), &mut long, long);
                    // Nothing is given for movement that a program made up.
                    if came != u32::MAX && !from.hDevice.is_null() {
                        name = called(from.hDevice);
                    }
                }
                let over = message.message == WM_TIMER || name.is_some();
                DefWindowProcW(message.hwnd, message.message, message.wParam, message.lParam);
                if over {
                    break;
                }
            }
            RegisterRawInputDevices(&old.unwrap_or(mice(null_mut(), RIDEV_REMOVE)), 1, size);
        }
        DestroyWindow(window);
        name
    }
}

fn called(device: HANDLE) -> Option<String> {
    let (mut name, mut long) = ([0u16; 512], 512);
    // SAFETY: the buffer is as long as it's said to be.
    let came = unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, name.as_mut_ptr().cast(), &mut long) };
    (came != u32::MAX && came > 0).then(|| String::from_utf16_lossy(name.split(|letter| *letter == 0).next().unwrap_or_default()))
}
