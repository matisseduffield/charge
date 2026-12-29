//! Which of several is in use: the headphones that Windows plays through, and the mouse that moves the pointer. Only looked up while
//! there's more than one to choose from.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Where something is, in the way that `Item::via` begins, out of what Windows calls it or the thing it belongs to.
pub fn place(id: &str) -> Option<String> {
    let id = id.to_ascii_uppercase();
    let number = |what: &str| id.find(what).and_then(|at| id.get(at + what.len()..at + what.len() + 4)).filter(|four| four.bytes().all(|b| b.is_ascii_hexdigit()));
    // By Bluetooth there's an & after VID. A serial number may look like one of its addresses, so this comes first.
    if let (Some(maker), Some(product)) = (number("VID_"), number("PID_")) {
        return Some(format!("{maker}:{product}"));
    }
    (id.contains("BTH") || id.contains("{0000")).then(|| crate::bluetooth::address(&id)).flatten().map(|address| format!("bt/{address}"))
}

/// Where Windows plays, the likeliest first: what's chosen as the output, and then whatever else is being played on. A program such as
/// Sonar has an output of its own, and plays that on the real one.
pub fn outputs() -> Vec<String> {
    use windows::Win32::{
        Media::Audio::{AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender},
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
    };
    let id = |device: &IMMDevice| {
        // SAFETY: Windows made the text for us, and wants it given back.
        unsafe {
            let id = device.GetId().ok()?;
            let text = id.to_string().ok();
            CoTaskMemFree(Some(id.0.cast()));
            text
        }
    };
    let plays = |device: &IMMDevice| {
        // SAFETY: plain calls, on things that count who still needs them.
        unsafe {
            let sessions = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|manager| manager.GetSessionEnumerator()).ok()?;
            let many = sessions.GetCount().ok()?;
            Some((0..many).any(|at| sessions.GetSession(at).and_then(|session| session.GetState()).is_ok_and(|state| state == AudioSessionStateActive)))
        }
    };
    let look = || {
        // SAFETY: as above.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let mut ids: Vec<String> = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().and_then(|device| id(&device)).into_iter().collect();
            if let Ok(all) = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                let each = (0..all.GetCount().unwrap_or(0)).filter_map(|at| all.Item(at).ok());
                ids.extend(each.filter(|device| plays(device) == Some(true)).filter_map(|device| id(&device)));
            }
            Some(ids)
        }
    };
    // SAFETY: undone below if it was done, once nothing of it is used any more.
    let begun = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let ids = look().unwrap_or_default();
    if begun {
        // SAFETY: goes with the one above.
        unsafe { CoUninitialize() };
    }
    let mut places = Vec::new();
    for id in ids {
        // What an output belongs to is above it in Windows' list, and that says what it is.
        if let Some(place) = crate::windows::above(&format!("SWD\\MMDEVAPI\\{id}")).iter().find_map(|id| place(id))
            && !places.contains(&place)
        {
            places.push(place);
        }
    }
    places
}

static LISTENS: AtomicBool = AtomicBool::new(false);
/// When it last heard one, in milliseconds since Windows began.
static HEARD: AtomicU64 = AtomicU64::new(0);

/// The pointer is over the icon, so a mouse is being moved right now. Says which one, once, at the next bit of movement. It hears that
/// something moved, not where to, and it stops at once: there's nothing left running while nobody is there.
pub fn mouse(tell: impl FnOnce(String) + Send + 'static) {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    // SAFETY: only reads a clock.
    let now = || unsafe { GetTickCount64() };
    let last = HEARD.load(Relaxed);
    if last != 0 && now().saturating_sub(last) < 1500 || LISTENS.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let moved = crate::windows::moved();
        HEARD.store(now(), Relaxed);
        LISTENS.store(false, Relaxed);
        if let Some(place) = moved.as_deref().and_then(place) {
            tell(place);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_the_same_however_windows_puts_it() {
        for (id, wanted) in [
            (r"USB\VID_03F0&PID_098D&MI_00\7&1A2B3C4D&0&0000", Some("03F0:098D")),
            (r"\\?\HID#VID_046D&PID_C547&MI_00#8&2f1a5b7&0&0000#{378de44c-56ef-11d1-bc8c-00a0c91405dd}", Some("046D:C547")),
            // Its serial number has twelve digits, like an address.
            (r"USB\VID_1038&PID_12E0\0123456789AB", Some("1038:12E0")),
            (r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b034_REV&0014_f84e17a1b2c3&Col01#a&1b2c3d4&0&0000#{378de44c-56ef-11d1-bc8c-00a0c91405dd}", Some("bt/F84E17A1B2C3")),
            (r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0DF0\7&2D6C0B3F&0&AC800A1B2C3D_C00000000", Some("bt/AC800A1B2C3D")),
            (r"HDAUDIO\FUNC_01&VEN_1002&DEV_AA01&SUBSYS_00AA0100&REV_1008\5&1CD8DB35&0&0001", None),
            (r"ROOT\MEDIA\0001", None),
            ("", None),
        ] {
            assert_eq!(place(id).as_deref(), wanted, "{id}");
        }
    }

    #[test]
    fn asking_windows_is_harmless() {
        let places = outputs();
        assert!(places.iter().all(|place| place.starts_with("bt/") || place.as_bytes().get(4) == Some(&b':')), "{places:?}");
        assert_eq!(crate::windows::above(r"SWD\MMDEVAPI\NOTHING"), Vec::<String>::new());
    }
}
