//! Windows system status for the same feed Linux gets from procfs/sysfs:
//! battery (`GetSystemPowerStatus`), RAM (`GlobalMemoryStatusEx`), CPU load
//! (`GetSystemTimes`), network bytes (`GetIfTable2`) and system-drive space
//! (`GetDiskFreeSpaceExW`). Read-only, no admin rights, nothing leaves the
//! machine.
//!
//! The conversions are plain functions so they are tested on every OS; only
//! [`read`] (the Win32 calls) is `cfg(windows)`. There is no CPU temperature
//! on Windows without WMI/COM or a driver, so `cpu_temp_c` stays `None` (the
//! overheat reaction simply never fires there).

use crate::procfs::{CpuTimes, MemInfo, NetCounters};
use crate::sysfs::{Battery, PowerState};

/// `ACLineStatus` / `BatteryFlag` / `BatteryLifePercent` "unknown" value.
const UNKNOWN: u8 = 255;
/// `BatteryFlag` bits.
const FLAG_CHARGING: u8 = 8;
const FLAG_NO_BATTERY: u8 = 128;

/// `IfOperStatusUp`.
pub const OPER_UP: i32 = 1;
/// `IF_TYPE_ETHERNET_CSMACD` and `IF_TYPE_IEEE80211`.
pub const IF_ETHERNET: u32 = 6;
pub const IF_WIFI: u32 = 71;
/// `InterfaceAndOperStatusFlags` bits: `HardwareInterface`, `EndPointInterface`.
const IF_HARDWARE: u8 = 1;
const IF_ENDPOINT: u8 = 1 << 7;

/// `SYSTEM_POWER_STATUS` → [`PowerState`] (`None` battery on desktops).
pub fn power_from_status(ac_line: u8, battery_flag: u8, percent: u8) -> PowerState {
    let ac_online = match ac_line {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let has_battery = battery_flag != UNKNOWN && battery_flag & FLAG_NO_BATTERY == 0;
    if !has_battery {
        return PowerState {
            batteries: Vec::new(),
            ac_online,
        };
    }
    let capacity = (percent != UNKNOWN && percent <= 100).then_some(f32::from(percent));
    let status = if battery_flag & FLAG_CHARGING != 0 {
        "Charging"
    } else if ac_online == Some(true) {
        // Plugged in, not charging: full (or charge-limited).
        "Full"
    } else {
        "Discharging"
    };
    PowerState {
        batteries: vec![Battery {
            name: "Battery".into(),
            capacity,
            status: status.into(),
            energy_now: None,
            energy_full: None,
        }],
        ac_online,
    }
}

/// `GetSystemTimes` (100 ns ticks; kernel time includes idle) → [`CpuTimes`].
pub fn cpu_times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
    CpuTimes {
        total: kernel.saturating_add(user),
        idle,
    }
}

/// `GlobalMemoryStatusEx` physical memory → [`MemInfo`].
pub fn mem_info(total_phys: u64, avail_phys: u64) -> Option<MemInfo> {
    (total_phys > 0).then_some(MemInfo {
        total_kb: total_phys / 1024,
        available_kb: avail_phys / 1024,
    })
}

/// One `MIB_IF_ROW2`, reduced to what the feed needs.
#[derive(Debug, Clone, Copy)]
pub struct IfRow {
    pub if_type: u32,
    pub flags: u8,
    pub oper_status: i32,
    pub in_octets: u64,
    pub out_octets: u64,
}

impl IfRow {
    /// A connected physical Ethernet / Wi-Fi adapter (virtual switches,
    /// tunnels, loopback and endpoint devices are left out, like the Linux
    /// reader's "physical interfaces only").
    pub fn is_physical_up(&self) -> bool {
        (self.if_type == IF_ETHERNET || self.if_type == IF_WIFI)
            && self.oper_status == OPER_UP
            && self.flags & IF_HARDWARE != 0
            && self.flags & IF_ENDPOINT == 0
    }
}

/// Sum of the physical adapters' byte counters (`None` without any).
pub fn sum_net(rows: &[IfRow]) -> Option<NetCounters> {
    let mut any = false;
    let mut c = NetCounters::default();
    for r in rows.iter().filter(|r| r.is_physical_up()) {
        any = true;
        c.rx_bytes = c.rx_bytes.saturating_add(r.in_octets);
        c.tx_bytes = c.tx_bytes.saturating_add(r.out_octets);
    }
    any.then_some(c)
}

#[cfg(windows)]
mod live {
    use super::*;
    use crate::monitor::Sample;
    use crate::sysfs::DiskUsage;
    use lillith_core::config::MonitorConfig;
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
    };
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    fn ticks(t: &FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    fn power() -> PowerState {
        // SAFETY: plain out-struct, fully written on success.
        let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
            return PowerState::default();
        }
        power_from_status(s.ACLineStatus, s.BatteryFlag, s.BatteryLifePercent)
    }

    fn cpu() -> Option<CpuTimes> {
        let z = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut idle, mut kernel, mut user) = (z, z, z);
        // SAFETY: three valid out pointers.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        Some(cpu_times(ticks(&idle), ticks(&kernel), ticks(&user)))
    }

    fn mem() -> Option<MemInfo> {
        // SAFETY: dwLength is set as the API requires.
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            return None;
        }
        mem_info(m.ullTotalPhys, m.ullAvailPhys)
    }

    fn net() -> Option<NetCounters> {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: on success `table` points at NumEntries rows until freed.
        if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
            return None;
        }
        let rows: Vec<IfRow> = unsafe {
            let n = (*table).NumEntries as usize;
            let first = std::ptr::addr_of!((*table).Table) as *const _;
            std::slice::from_raw_parts(first, n)
                .iter()
                .map(
                    |r: &windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2| IfRow {
                        if_type: r.Type,
                        flags: r.InterfaceAndOperStatusFlags._bitfield,
                        oper_status: r.OperStatus,
                        in_octets: r.InOctets,
                        out_octets: r.OutOctets,
                    },
                )
                .collect()
        };
        unsafe { FreeMibTable(table as *const _) };
        sum_net(&rows)
    }

    fn disk() -> Option<DiskUsage> {
        // The system drive ("C:\"), like Linux's "/".
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let root: Vec<u16> = format!("{drive}\\")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        // SAFETY: NUL-terminated path, three valid out pointers.
        if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) } == 0 {
            return None;
        }
        Some(DiskUsage {
            total_bytes: total,
            avail_bytes: avail,
        })
    }

    /// One snapshot of the status feed (everything else stays at its
    /// default: no VPN, USB, backlight or route data on Windows here).
    pub fn read(_cfg: &MonitorConfig) -> Sample {
        Sample {
            cpu: cpu(),
            ram_percent: mem().map(|m| m.used_percent()),
            power: power(),
            disk_usage: disk(),
            net: net(),
            ..Sample::default()
        }
    }
}

#[cfg(windows)]
pub use live::read;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_status_maps_to_battery_states() {
        // On battery at 14 %.
        let p = power_from_status(0, 1, 14);
        assert_eq!(p.percent(), Some(14.0));
        assert!(p.discharging() && !p.charging());
        // Plugged in and charging.
        let p = power_from_status(1, 9, 40);
        assert!(p.charging() && !p.discharging());
        assert_eq!(p.batteries[0].status, "Charging");
        // Plugged in, full.
        let p = power_from_status(1, 1, 100);
        assert_eq!(p.batteries[0].status, "Full");
        // Desktop: no battery flag, AC only.
        let p = power_from_status(1, 128, 255);
        assert!(p.batteries.is_empty() && p.percent().is_none());
        assert_eq!(p.ac_online, Some(true));
        // Unknown everything.
        let p = power_from_status(255, 255, 255);
        assert!(p.batteries.is_empty() && p.ac_online.is_none());
        // Unknown percent keeps the battery but not a number.
        assert_eq!(power_from_status(0, 2, 255).percent(), None);
    }

    #[test]
    fn cpu_times_treat_kernel_as_including_idle() {
        use crate::procfs::cpu_percent;
        let a = cpu_times(1_000, 2_000, 1_000); // total 3000
        let b = cpu_times(1_500, 2_600, 1_400); // total 4000, idle +500
        assert_eq!(cpu_percent(a, b), Some(50.0));
    }

    #[test]
    fn memory_percent_from_physical_bytes() {
        let m = mem_info(16 << 30, 4 << 30).unwrap();
        assert!((m.used_percent() - 75.0).abs() < 0.01);
        assert!(mem_info(0, 0).is_none());
    }

    #[test]
    fn net_sums_only_connected_physical_adapters() {
        let row = |t, f, o, i, out| IfRow {
            if_type: t,
            flags: f,
            oper_status: o,
            in_octets: i,
            out_octets: out,
        };
        assert_eq!(sum_net(&[]), None);
        let rows = [
            row(IF_WIFI, 1, OPER_UP, 1_000, 200),
            row(IF_ETHERNET, 1, OPER_UP, 500, 50),
            row(IF_ETHERNET, 1, 2, 9_999, 9_999),       // down
            row(IF_ETHERNET, 0, OPER_UP, 7_777, 7_777), // virtual switch
            row(IF_ETHERNET, 1 | 128, OPER_UP, 6_666, 6_666), // endpoint
            row(24, 0, OPER_UP, 8_888, 8_888),          // loopback
            row(131, 0, OPER_UP, 5_555, 5_555),         // tunnel
        ];
        let c = sum_net(&rows).unwrap();
        assert_eq!((c.rx_bytes, c.tx_bytes), (1_500, 250));
        assert_eq!(sum_net(&rows[2..]), None);
    }
}
