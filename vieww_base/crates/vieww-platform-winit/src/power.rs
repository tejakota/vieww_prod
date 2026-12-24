//! Where the machine's power is coming from, and whether it asked to save it.
//!
//! # Why
//!
//! A phone tells an app a great deal about itself (`crate::sensors`,
//! `crate::thermal`); a laptop told it nothing, so an interface on a battery
//! at four per cent idled the same glow it runs on the mains. This is the one
//! device sense every laptop has, and the quality governor
//! ([`crate::governor`]) reads it: on a battery the idle motion stops, and
//! while the OS is saving power the paid-for effects stay off.
//!
//! # What is read
//!
//! | | source | battery saver |
//! |---|---|---|
//! | Linux | `/sys/class/power_supply/*` (`type`, `online`, `status`, `capacity`) | `/sys/firmware/acpi/platform_profile` = `low-power` |
//! | Windows | `GetSystemPowerStatus` | its `SystemStatusFlag` |
//! | macOS | `IOPSGetProvidingPowerSourceType` | `NSProcessInfo.lowPowerModeEnabled` |
//! | Android, iOS, web | not read here | — |
//!
//! Every answer is an `Option`: a question the platform does not answer stays
//! unanswered, and [`PowerReading::saving`] treats "unknown" as "no" so a
//! machine that says nothing keeps its full interface.
//!
//! # What it costs
//!
//! A handful of small file reads on Linux and one system call elsewhere. The
//! governor asks at most once every [`POLL`], and only on a frame that is
//! being drawn anyway — an idle window never wakes to ask.

use std::time::Duration;

/// How often it is worth asking again. A charger is plugged in a few times a
/// day; ten seconds is soon enough that the interface follows and long enough
/// that asking is never a cost.
pub const POLL: Duration = Duration::from_secs(10);

/// One reading. `None` where the platform does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PowerReading {
    /// `true` when the machine is drawing from its battery.
    pub on_battery: Option<bool>,
    /// `true` while the OS's own battery saver or low-power mode is on.
    pub saver: Option<bool>,
    /// Charge, 0 to 100.
    pub percent: Option<u8>,
}

impl PowerReading {
    /// A battery at or below this is treated as saving, whatever the OS says:
    /// the last tenth is the one a person is watching.
    pub const LOW_PERCENT: u8 = 10;

    /// Whether the interface should spend as little as it can: the OS asked,
    /// or the battery is nearly empty and nothing is charging it.
    #[must_use]
    pub fn saving(&self) -> bool {
        self.saver == Some(true)
            || (self.on_battery == Some(true)
                && self.percent.is_some_and(|p| p <= Self::LOW_PERCENT))
    }

    /// The one-line form a diagnostic prints.
    #[must_use]
    pub fn status_line(&self) -> String {
        let source = match self.on_battery {
            Some(true) => "on battery",
            Some(false) => "on mains",
            None => "power source unknown",
        };
        let mut line = source.to_owned();
        if let Some(percent) = self.percent {
            line += &format!(", {percent}%");
        }
        if self.saver == Some(true) {
            line += ", saving power";
        }
        line
    }
}

/// Read the machine's power state now.
#[must_use]
pub fn power_reading() -> PowerReading {
    #[cfg(target_os = "linux")]
    {
        linux::read(std::path::Path::new("/sys"))
    }
    #[cfg(target_os = "windows")]
    {
        windows::read()
    }
    #[cfg(target_os = "macos")]
    {
        macos::read()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        PowerReading::default()
    }
}

/// One entry of `/sys/class/power_supply`, as sysfs spells it.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
#[derive(Debug, Clone, Default)]
struct Supply {
    /// `type`: `Mains`, `Battery`, `USB`, `USB_PD`…
    kind: String,
    /// `online`, for a charger.
    online: Option<bool>,
    /// `status`, for a battery: `Discharging`, `Charging`, `Full`…
    status: Option<String>,
    /// `capacity`, 0 to 100.
    capacity: Option<u8>,
}

/// What a set of power supplies adds up to. Shared by the Linux reader and
/// its tests.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn from_supplies(supplies: &[Supply]) -> PowerReading {
    let mut mains_online = None;
    let mut discharging = false;
    let mut has_battery = false;
    let mut battery_spoke = false;
    let mut percent = None;
    for Supply {
        kind,
        online,
        status,
        capacity,
    } in supplies
    {
        match kind.as_str() {
            // A laptop's own battery. `scope` = Device batteries (a mouse, a
            // headset) are filtered out by the caller.
            "Battery" => {
                has_battery = true;
                battery_spoke |= status.is_some();
                if status.as_deref() == Some("Discharging") {
                    discharging = true;
                }
                if percent.is_none() {
                    percent = *capacity;
                }
            }
            // `Mains` is the barrel plug; a USB-C charger reports one of the
            // `USB*` types with the same `online` file.
            kind if kind == "Mains" || kind.starts_with("USB") => {
                if let Some(online) = online {
                    mains_online = Some(mains_online.unwrap_or(false) || *online);
                }
            }
            _ => {}
        }
    }
    let on_battery = if !has_battery {
        // No battery at all: a desktop, which is on the mains by definition.
        Some(false)
    } else if discharging {
        Some(true)
    } else if battery_spoke {
        // Charging, full, or held at a charge limit ("Not charging"): nothing
        // is being drawn down.
        Some(false)
    } else {
        // The battery gave no status. Go by the charger, if it said anything.
        mains_online.map(|online: bool| !online)
    };
    PowerReading {
        on_battery,
        saver: None,
        percent,
    }
}

#[cfg(any(target_os = "linux", test))]
mod linux {
    use super::{from_supplies, PowerReading, Supply};
    use std::path::Path;

    fn text(path: &Path) -> Option<String> {
        std::fs::read_to_string(path)
            .ok()
            .map(|s| s.trim().to_owned())
    }

    /// Read under `root` (`/sys` on a real machine; a temporary folder in the
    /// tests, which is why the root is a parameter).
    pub(super) fn read(root: &Path) -> PowerReading {
        let dir = root.join("class/power_supply");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            // No power-supply class at all (a container, a minimal kernel):
            // nothing was learned, and that is what is reported.
            return PowerReading::default();
        };
        let mut supplies = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(kind) = text(&path.join("type")) else {
                continue;
            };
            // A wireless mouse's battery is a power supply too. `scope` says
            // whose it is; only the system's own counts.
            if text(&path.join("scope")).is_some_and(|scope| scope == "Device") {
                continue;
            }
            let online = text(&path.join("online")).map(|v| v == "1");
            let status = text(&path.join("status"));
            let capacity = text(&path.join("capacity")).and_then(|v| v.parse::<u8>().ok());
            supplies.push(Supply {
                kind,
                online,
                status,
                capacity: capacity.map(|c| c.min(100)),
            });
        }
        let mut reading = from_supplies(&supplies);
        // The firmware's own profile switch, where the machine has one: the
        // setting GNOME's "Power Saver" and `powerprofilesctl` write.
        reading.saver = text(&root.join("firmware/acpi/platform_profile"))
            .map(|profile| profile == "low-power");
        reading
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::PowerReading;

    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    }

    pub(super) fn read() -> PowerReading {
        let mut status = SystemPowerStatus::default();
        // SAFETY: `status` is a valid, writable SYSTEM_POWER_STATUS (twelve
        // bytes, laid out as the Windows SDK declares it) for the call.
        let ok = unsafe { GetSystemPowerStatus(&mut status) } != 0;
        if !ok {
            return PowerReading::default();
        }
        // BatteryFlag 128: no system battery. A desktop is on the mains.
        let no_battery = status.battery_flag != 255 && status.battery_flag & 128 != 0;
        let on_battery = match status.ac_line_status {
            0 => Some(!no_battery),
            1 => Some(false),
            _ if no_battery => Some(false),
            _ => None,
        };
        PowerReading {
            on_battery,
            // SystemStatusFlag 1: battery saver is on (Windows 10 and later).
            saver: Some(status.system_status_flag == 1),
            percent: (status.battery_life_percent <= 100 && !no_battery)
                .then_some(status.battery_life_percent),
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::PowerReading;
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> *const c_void;
        fn IOPSGetProvidingPowerSourceType(snapshot: *const c_void) -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(object: *const c_void);
        fn CFStringGetCString(
            string: *const c_void,
            buffer: *mut c_char,
            size: isize,
            encoding: u32,
        ) -> u8;
    }
    const UTF8: u32 = 0x0800_0100;

    fn providing() -> Option<String> {
        // SAFETY: `IOPSCopyPowerSourcesInfo` returns an owned snapshot or
        // null; `IOPSGetProvidingPowerSourceType` borrows a constant string
        // from it (never released by us); the buffer is 64 writable bytes and
        // `CFStringGetCString` NUL-terminates what it writes when it succeeds.
        unsafe {
            let snapshot = IOPSCopyPowerSourcesInfo();
            if snapshot.is_null() {
                return None;
            }
            let kind = IOPSGetProvidingPowerSourceType(snapshot);
            let mut buffer = [0 as c_char; 64];
            let name = (!kind.is_null()
                && CFStringGetCString(kind, buffer.as_mut_ptr(), 64, UTF8) != 0)
                .then(|| {
                    CStr::from_ptr(buffer.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                });
            CFRelease(snapshot);
            name
        }
    }

    fn low_power_mode() -> Option<bool> {
        use objc2::msg_send;
        use objc2::runtime::{AnyClass, AnyObject, Bool};
        use objc2::sel;

        let class = AnyClass::get("NSProcessInfo")?;
        // SAFETY: `processInfo` is a zero-argument class method returning the
        // shared object; `isLowPowerModeEnabled` (macOS 12) is a zero-argument
        // BOOL getter and is only sent when the object answers to it.
        unsafe {
            let info: *mut AnyObject = msg_send![class, processInfo];
            if info.is_null() {
                return None;
            }
            let answers: Bool = msg_send![info, respondsToSelector: sel!(isLowPowerModeEnabled)];
            if !answers.as_bool() {
                return None;
            }
            let on: Bool = msg_send![info, isLowPowerModeEnabled];
            Some(on.as_bool())
        }
    }

    pub(super) fn read() -> PowerReading {
        PowerReading {
            // "AC Power", "Battery Power" or "UPS Power".
            on_battery: providing().map(|kind| kind == "Battery Power"),
            saver: low_power_mode(),
            percent: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn supply(
        kind: &str,
        online: Option<bool>,
        status: Option<&str>,
        capacity: Option<u8>,
    ) -> Supply {
        Supply {
            kind: kind.to_owned(),
            online,
            status: status.map(str::to_owned),
            capacity,
        }
    }

    #[test]
    fn a_laptop_unplugged_is_on_its_battery() {
        let reading = from_supplies(&[
            supply("Mains", Some(false), None, None),
            supply("Battery", None, Some("Discharging"), Some(63)),
        ]);
        assert_eq!(reading.on_battery, Some(true));
        assert_eq!(reading.percent, Some(63));
        assert!(!reading.saving());
    }

    #[test]
    fn a_laptop_charging_or_full_is_on_the_mains() {
        for status in ["Charging", "Full", "Not charging"] {
            let reading = from_supplies(&[
                supply("Mains", Some(true), None, None),
                supply("Battery", None, Some(status), Some(80)),
            ]);
            assert_eq!(reading.on_battery, Some(false), "{status}");
        }
    }

    #[test]
    fn a_usb_c_charger_counts_as_the_mains() {
        let reading = from_supplies(&[
            supply("USB_PD", Some(true), None, None),
            supply("Battery", None, Some("Charging"), Some(40)),
        ]);
        assert_eq!(reading.on_battery, Some(false));
    }

    #[test]
    fn a_silent_battery_goes_by_the_charger() {
        let silent = supply("Battery", None, None, None);
        assert_eq!(
            from_supplies(&[supply("Mains", Some(false), None, None), silent.clone()]).on_battery,
            Some(true)
        );
        assert_eq!(
            from_supplies(&[supply("Mains", Some(true), None, None), silent.clone()]).on_battery,
            Some(false)
        );
        assert_eq!(from_supplies(&[silent]).on_battery, None);
    }

    #[test]
    fn a_desktop_with_no_battery_is_on_the_mains() {
        assert_eq!(from_supplies(&[]).on_battery, Some(false));
        assert_eq!(
            from_supplies(&[supply("Mains", Some(true), None, None)]).on_battery,
            Some(false)
        );
    }

    #[test]
    fn a_nearly_empty_battery_saves_whatever_the_os_says() {
        let low = PowerReading {
            on_battery: Some(true),
            saver: Some(false),
            percent: Some(PowerReading::LOW_PERCENT),
        };
        assert!(low.saving());
        // The same charge with the charger in is not an emergency.
        assert!(!PowerReading {
            on_battery: Some(false),
            ..low
        }
        .saving());
        // And nothing known is nothing assumed.
        assert!(!PowerReading::default().saving());
    }

    #[test]
    fn the_status_line_says_what_was_read() {
        let reading = PowerReading {
            on_battery: Some(true),
            saver: Some(true),
            percent: Some(8),
        };
        assert_eq!(reading.status_line(), "on battery, 8%, saving power");
        assert_eq!(
            PowerReading::default().status_line(),
            "power source unknown"
        );
    }

    /// The reader against a sysfs tree written for the test: the same files a
    /// real laptop has, including a mouse whose battery must not count.
    #[test]
    fn the_linux_reader_reads_a_sysfs_tree() {
        let root = std::env::temp_dir().join(format!(
            "vieww-power-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let put = |rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        put("class/power_supply/ACAD/type", "Mains\n");
        put("class/power_supply/ACAD/online", "0\n");
        put("class/power_supply/BAT0/type", "Battery\n");
        put("class/power_supply/BAT0/status", "Discharging\n");
        put("class/power_supply/BAT0/capacity", "47\n");
        put("class/power_supply/hidpp_battery_0/type", "Battery\n");
        put("class/power_supply/hidpp_battery_0/scope", "Device\n");
        put("class/power_supply/hidpp_battery_0/status", "Discharging\n");
        put("class/power_supply/hidpp_battery_0/capacity", "5\n");
        put("firmware/acpi/platform_profile", "low-power\n");

        let reading = linux::read(&root);
        assert_eq!(reading.on_battery, Some(true));
        assert_eq!(reading.percent, Some(47), "the laptop's, not the mouse's");
        assert_eq!(reading.saver, Some(true));
        assert!(reading.saving());

        // Plugged in, balanced profile.
        put("class/power_supply/ACAD/online", "1\n");
        put("class/power_supply/BAT0/status", "Charging\n");
        put("firmware/acpi/platform_profile", "balanced\n");
        let reading = linux::read(&root);
        assert_eq!(reading.on_battery, Some(false));
        assert_eq!(reading.saver, Some(false));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What this machine says about itself, printed, for a run on real
    /// hardware (`--ignored --nocapture`): the reading the governor acts on.
    #[test]
    #[ignore = "prints this machine's own reading"]
    fn this_machine() {
        eprintln!("MEASURE power: {}", power_reading().status_line());
        eprintln!(
            "MEASURE device: {}",
            crate::device_tier::device_facts().status_line()
        );
        eprintln!(
            "MEASURE quality: {:?}",
            crate::device_tier::default_quality_profile()
        );
        eprintln!("MEASURE thermal: {:?}", crate::thermal::thermal_reading());
    }

    #[test]
    fn a_machine_with_no_power_class_says_nothing() {
        let root = std::env::temp_dir().join(format!("vieww-power-none-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(linux::read(&root), PowerReading::default());
        let _ = std::fs::remove_dir_all(&root);
    }
}
