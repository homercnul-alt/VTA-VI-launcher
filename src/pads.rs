//! Which game pads are plugged in, for the launcher's line under the PC's:
//! PlayStation pads read from the HID devices Windows lists (DualSense,
//! DualSense Edge, DualShock 4 and its USB adapter, over USB or Bluetooth),
//! and XInput's four slots (Xbox pads, and any pad a remapper such as Steam
//! Input or DS4Windows presents as one). Refreshed every two seconds while
//! the window is open.

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};

/// A PlayStation pad seen: its name, and whether it is on Bluetooth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sony {
    pub name: &'static str,
    pub bluetooth: bool,
}

/// The pads seen at one look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub playstation: Vec<Sony>,
    pub xinput: usize,
}

/// The PlayStation pad a HID device instance id names: `HID\VID_054C&PID_0CE6&MI_03\...` on USB,
/// `HID\{00001124-...}_VID&0002054C_PID&0CE6\...` on Bluetooth.
pub fn sony_in(id: &str) -> Option<Sony> {
    let id = id.to_ascii_uppercase();
    let hex = |key: &str| -> Option<u16> {
        let at = id.find(key)? + key.len();
        u16::from_str_radix(id.get(at..at + 4)?, 16).ok()
    };
    let (vendor, bluetooth) = match hex("VID_") {
        Some(v) => (v, false),
        None => (hex("VID&0002")?, true),
    };
    let product = hex("PID_").or_else(|| hex("PID&"))?;
    if vendor != 0x054C {
        return None;
    }
    let name = match product {
        0x0CE6 => "DualSense",
        0x0DF2 => "DualSense Edge",
        0x05C4 | 0x09CC => "DualShock 4",
        0x0BA0 => "DualShock 4 (adaptateur)",
        _ => return None,
    };
    Some(Sony { name, bluetooth })
}

/// The launcher's line for what was seen.
pub fn line(seen: &Seen) -> String {
    let mut parts: Vec<String> = seen
        .playstation
        .iter()
        .map(|s| format!("{} ({})", s.name, if s.bluetooth { "Bluetooth" } else { "USB" }))
        .collect();
    if seen.xinput > 0 {
        parts.push(if seen.xinput == 1 { "manette Xbox / XInput".to_owned() } else { format!("{} manettes Xbox / XInput", seen.xinput) });
    }
    match parts.len() {
        0 => "Manette : aucune détectée ✗ (branche-la avant de jouer)".to_owned(),
        1 => format!("Manette : {} connectée ✓", parts[0]),
        _ => format!("Manettes : {} connectées ✓", parts.join(", ")),
    }
}

/// Looks at the pads now.
pub fn seen() -> Seen {
    Seen { playstation: playstation(), xinput: xinput() }
}

fn xinput() -> usize {
    (0..4u32)
        .filter(|&slot| {
            // SAFETY: a state of our own for the call to fill.
            let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
            // SAFETY: plain call into XInput with our own out-parameter.
            unsafe { XInputGetState(slot, &mut state) == 0 }
        })
        .count()
}

fn playstation() -> Vec<Sony> {
    let enumerator: Vec<u16> = "HID\0".encode_utf16().collect();
    // SAFETY: plain SetupAPI calls; the list is destroyed below and the buffers are ours.
    unsafe {
        let set = SetupDiGetClassDevsW(std::ptr::null(), enumerator.as_ptr(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES);
        if set == INVALID_HANDLE_VALUE as _ {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut ids: Vec<String> = Vec::new();
        for index in 0..512u32 {
            let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
            info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, index, &mut info) == 0 {
                break;
            }
            let mut buf = [0u16; 512];
            let mut len = 0u32;
            if SetupDiGetDeviceInstanceIdW(set, &info, buf.as_mut_ptr(), buf.len() as u32, &mut len) == 0 {
                continue;
            }
            let id = String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]);
            // One pad can list several HID collections: one entry by its device (the id without its last part).
            let device = id.rsplit_once('\\').map_or(id.as_str(), |(d, _)| d).to_owned();
            if let Some(sony) = sony_in(&id)
                && !ids.contains(&device)
            {
                ids.push(device);
                found.push(sony);
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sony_pads_from_hid_ids_on_usb_and_bluetooth() {
        assert_eq!(sony_in(r"HID\VID_054C&PID_0CE6&MI_03\8&2315BD10&0&0000"), Some(Sony { name: "DualSense", bluetooth: false }));
        assert_eq!(
            sony_in(r"HID\{00001124-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&09CC\9&1A2B3C&0&0000"),
            Some(Sony { name: "DualShock 4", bluetooth: true })
        );
        assert_eq!(sony_in(r"hid\vid_054c&pid_0df2\x").map(|s| s.name), Some("DualSense Edge"));
        assert_eq!(sony_in(r"HID\VID_045E&PID_0B12&IG_00\x"), None);
        assert_eq!(sony_in(r"HID\VID_054C&PID_1234\x"), None);
        assert_eq!(sony_in("HID_DEVICE_SYSTEM_GAME"), None);
    }

    #[test]
    fn says_what_is_plugged_in() {
        let ds = Sony { name: "DualSense", bluetooth: false };
        assert_eq!(line(&Seen::default()), "Manette : aucune détectée ✗ (branche-la avant de jouer)");
        assert_eq!(line(&Seen { playstation: vec![ds], xinput: 0 }), "Manette : DualSense (USB) connectée ✓");
        assert_eq!(line(&Seen { playstation: vec![], xinput: 1 }), "Manette : manette Xbox / XInput connectée ✓");
        assert_eq!(
            line(&Seen { playstation: vec![ds], xinput: 2 }),
            "Manettes : DualSense (USB), 2 manettes Xbox / XInput connectées ✓"
        );
    }
}

#[cfg(test)]
mod live {
    /// What is plugged in on this PC now (run by hand: `cargo test -- --ignored pads_now --nocapture`).
    #[test]
    #[ignore]
    fn pads_now() {
        println!("{}", super::line(&super::seen()));
    }
}
