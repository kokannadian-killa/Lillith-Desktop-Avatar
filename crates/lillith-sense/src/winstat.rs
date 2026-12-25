//! Windows system status for the monitor: CPU, RAM, battery / AC and the
//! system drive's free space and network byte counters (`GetIfTable2`), read
//! with plain Win32 calls (no WMI, no
//! services, nothing leaves the machine). Linux reads the same readings from
//! procfs / sysfs instead (see [`crate::sysfs`]).
//!
//! CPU temperature has no unprivileged Win32 API (it needs WMI
//! `MSAcpi_ThermalZoneTemperature` as admin, and most laptops don't fill it
//! in), so it stays `None` and the chat line says "unknown" rather than
//! guessing.
//!
//! The converters below are pure so they are tested on every platform; only
//! `overlay` (Windows only) touches the OS.

use crate::procfs::{CpuTimes, NetCounters};
use crate::sysfs::{Battery, DiskUsage, PowerState};

/// [`CpuTimes`] from `GetSystemTimes` (100 ns ticks). Kernel time already
/// includes idle time, so busy = kernel + user − idle.
pub fn cpu_times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
    let total = kernel.saturating_add(user);
    CpuTimes {
        total,
        idle: idle.min(total),
    }
}

/// Used RAM percent from `GlobalMemoryStatusEx` (`None` if total is 0).
pub fn ram_percent(total: u64, avail: u64) -> Option<f32> {
    if total == 0 {
        return None;
    }
    let used = total.saturating_sub(avail);
    Some((used as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as f32)
}

/// `SYSTEM_POWER_STATUS.BatteryFlag`: no system battery.
const NO_BATTERY: u8 = 128;
/// `SYSTEM_POWER_STATUS.BatteryFlag`: charging.
const CHARGING: u8 = 8;
/// "Unknown" value of every `SYSTEM_POWER_STATUS` byte field.
const UNKNOWN: u8 = 255;

/// [`PowerState`] from `GetSystemPowerStatus`: `ac_line` 0 = offline,
/// 1 = online, 255 = unknown; `flag` 128 = no battery (desktops), 8 =
/// charging; `life` 0..=100 or 255 = unknown. Status strings match the
/// Linux power_supply ones so [`PowerState::discharging`] works unchanged.
pub fn power_state(ac_line: u8, flag: u8, life: u8) -> PowerState {
    let ac_online = match ac_line {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    if flag == UNKNOWN || flag & NO_BATTERY != 0 {
        return PowerState {
            batteries: Vec::new(),
            ac_online,
        };
    }
    let capacity = (life <= 100).then_some(life as f32);
    let status = if flag & CHARGING != 0 {
        "Charging"
    } else if ac_online == Some(false) {
        "Discharging"
    } else if ac_online == Some(true) && capacity == Some(100.0) {
        "Full"
    } else if ac_online == Some(true) {
        "Not charging"
    } else {
        "Unknown"
    };
    PowerState {
        batteries: vec![Battery {
            name: "BAT0".into(),
            capacity,
            status: status.into(),
            energy_now: None,
            energy_full: None,
        }],
        ac_online,
    }
}

/// [`DiskUsage`] from `GetDiskFreeSpaceExW` (`None` if total is 0).
pub fn disk_usage(total: u64, avail_to_caller: u64) -> Option<DiskUsage> {
    (total > 0).then_some(DiskUsage {
        total_bytes: total,
        avail_bytes: avail_to_caller.min(total),
    })
}

/// `IF_TYPE_SOFTWARE_LOOPBACK`.
const IF_LOOPBACK: u32 = 24;
/// `IF_TYPE_TUNNEL`.
const IF_TUNNEL: u32 = 131;

/// `InterfaceAndOperStatusFlags` bit 0: `HardwareInterface`.
const FLAG_HARDWARE: u8 = 1 << 0;
/// `InterfaceAndOperStatusFlags` bit 1: `FilterInterface` (an NDIS filter or
/// lightweight-filter module, which repeats its lower adapter's counters).
const FLAG_FILTER: u8 = 1 << 1;

/// Whether a `MIB_IF_ROW2` counts toward the network totals: a hardware
/// interface that is not loopback, not a tunnel (`Type` or `TunnelType`
/// set) and not a filter module. Filter rows and virtual adapters (WAN
/// miniports, VPN, Hyper-V, Wi-Fi Direct) repeat or mirror the bytes of the
/// physical adapter under them, so counting them would double count; this
/// matches Linux, which counts only physical interfaces. `flags` is the
/// row's `InterfaceAndOperStatusFlags` bitfield.
pub fn counts_iface(if_type: u32, tunnel_type: i32, flags: u8) -> bool {
    if_type != IF_LOOPBACK
        && if_type != IF_TUNNEL
        && tunnel_type == 0
        && flags & FLAG_FILTER == 0
        && flags & FLAG_HARDWARE != 0
}

/// Sums `(Type, TunnelType, InterfaceAndOperStatusFlags, InOctets, OutOctets)`
/// rows from `GetIfTable2`. Only totals are kept; interface names are never
/// read into the sample.
pub fn net_counters(rows: impl IntoIterator<Item = (u32, i32, u8, u64, u64)>) -> NetCounters {
    let mut sum = NetCounters::default();
    for (if_type, tunnel_type, flags, rx, tx) in rows {
        if counts_iface(if_type, tunnel_type, flags) {
            sum.rx_bytes = sum.rx_bytes.saturating_add(rx);
            sum.tx_bytes = sum.tx_bytes.saturating_add(tx);
        }
    }
    sum
}

/// Fills the Windows readings into `s` (each one stays as it was if its
/// call fails). Load average and temperature stay `None`.
#[cfg(windows)]
pub fn overlay(s: &mut crate::monitor::Sample) {
    if let Some(c) = os::cpu() {
        s.cpu = Some(c);
    }
    if let Some(r) = os::ram() {
        s.ram_percent = Some(r);
    }
    if let Some(p) = os::power() {
        s.power = p;
    }
    if let Some(d) = os::system_drive() {
        s.disk_usage = Some(d);
    }
    if let Some(n) = os::net() {
        s.net = Some(n);
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    fn ticks(f: &FILETIME) -> u64 {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    }

    pub fn cpu() -> Option<CpuTimes> {
        let z = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut i, mut k, mut u) = (z, z, z);
        // SAFETY: three valid, writable FILETIME out-parameters.
        let ok = unsafe { GetSystemTimes(&mut i, &mut k, &mut u) };
        (ok != 0).then(|| cpu_times(ticks(&i), ticks(&k), ticks(&u)))
    }

    pub fn ram() -> Option<f32> {
        // SAFETY: MEMORYSTATUSEX is plain data; dwLength is set as required.
        let m = unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) == 0 {
                return None;
            }
            m
        };
        ram_percent(m.ullTotalPhys, m.ullAvailPhys)
    }

    pub fn power() -> Option<PowerState> {
        // SAFETY: SYSTEM_POWER_STATUS is plain data and a valid out-parameter.
        let p = unsafe {
            let mut p: SYSTEM_POWER_STATUS = std::mem::zeroed();
            if GetSystemPowerStatus(&mut p) == 0 {
                return None;
            }
            p
        };
        Some(power_state(
            p.ACLineStatus,
            p.BatteryFlag,
            p.BatteryLifePercent,
        ))
    }

    pub fn system_drive() -> Option<DiskUsage> {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let root: Vec<u16> = format!("{}\\", drive.trim_end_matches('\\'))
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        // SAFETY: `root` is NUL-terminated UTF-16; the outs are valid u64s.
        let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok == 0 {
            return None;
        }
        disk_usage(total, avail)
    }

    /// Byte counters of every interface except loopback and tunnels.
    pub fn net() -> Option<NetCounters> {
        use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
        let mut table = std::ptr::null_mut();
        // SAFETY: `table` is a valid out-pointer; on success it receives a
        // table allocated by the OS, freed below with FreeMibTable.
        if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
            return None;
        }
        // SAFETY: `table` points to a MIB_IF_TABLE2 whose `Table` holds
        // `NumEntries` rows (the struct declares the first one inline).
        let sum = unsafe {
            let t = &*table;
            let rows = std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize);
            let sum = net_counters(rows.iter().map(|r| {
                (
                    r.Type,
                    r.TunnelType,
                    r.InterfaceAndOperStatusFlags._bitfield,
                    r.InOctets,
                    r.OutOctets,
                )
            }));
            FreeMibTable(table.cast());
            sum
        };
        Some(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_times_treat_kernel_as_including_idle() {
        let a = cpu_times(1_000, 1_500, 500);
        let b = cpu_times(1_600, 2_400, 800);
        assert_eq!(a.total, 2_000);
        assert_eq!(a.idle, 1_000);
        // 1200 ticks passed, 600 idle → 50 % busy.
        assert_eq!(crate::procfs::cpu_percent(a, b), Some(50.0));
        assert_eq!(cpu_times(9, 1, 1).idle, 2, "idle clamped to total");
    }

    #[test]
    fn ram_percent_from_memory_status() {
        assert_eq!(ram_percent(8_000, 2_000), Some(75.0));
        assert_eq!(ram_percent(0, 0), None);
        assert_eq!(ram_percent(100, 500), Some(0.0), "avail > total clamps");
    }

    #[test]
    fn power_states_map_to_linux_strings() {
        let on_battery = power_state(0, 0, 14);
        assert_eq!(on_battery.percent(), Some(14.0));
        assert!(on_battery.discharging() && !on_battery.charging());
        let charging = power_state(1, CHARGING, 60);
        assert!(charging.charging() && !charging.discharging());
        assert_eq!(charging.batteries[0].status, "Charging");
        assert_eq!(power_state(1, 0, 100).batteries[0].status, "Full");
        assert_eq!(power_state(1, 0, 80).batteries[0].status, "Not charging");
        // Desktop: no battery, AC known.
        let desk = power_state(1, NO_BATTERY, UNKNOWN);
        assert!(desk.batteries.is_empty());
        assert_eq!(desk.percent(), None);
        assert_eq!(desk.ac_online, Some(true));
        // Everything unknown: graceful, nothing invented.
        assert_eq!(
            power_state(UNKNOWN, UNKNOWN, UNKNOWN),
            PowerState::default()
        );
        let no_life = power_state(UNKNOWN, 0, UNKNOWN);
        assert_eq!(no_life.percent(), None);
        assert_eq!(no_life.batteries[0].status, "Unknown");
        assert!(!no_life.discharging());
    }

    #[test]
    fn net_counters_skip_loopback_and_tunnels() {
        let rows = [
            (24, 0, 0b01, 500, 500),    // loopback
            (6, 0, 0b01, 1000, 200),    // Ethernet, hardware
            (71, 0, 0b01, 300, 50),     // Wi-Fi, hardware
            (131, 0, 0b01, 9000, 9000), // tunnel
            (6, 3, 0b01, 7000, 7000),   // tunnel type set
            (6, 0, 0b11, 1000, 200),    // filter module over the Ethernet
            (71, 0, 0b10, 300, 50),     // lightweight filter over the Wi-Fi
            (6, 0, 0b00, 1000, 200),    // virtual adapter (not hardware)
        ];
        let c = net_counters(rows);
        assert_eq!((c.rx_bytes, c.tx_bytes), (1300, 250));
        assert!(!counts_iface(6, 0, 0b11), "filter interface skipped");
        assert!(counts_iface(6, 0, 0b01), "hardware interface counted");
        assert_eq!(net_counters([]), NetCounters::default());
    }

    #[test]
    fn disk_usage_from_free_space() {
        let d = disk_usage(1_000, 250).unwrap();
        assert_eq!(d.used_percent(), 75.0);
        assert_eq!(disk_usage(0, 0), None);
        assert_eq!(disk_usage(10, 99).unwrap().avail_bytes, 10);
    }
}
