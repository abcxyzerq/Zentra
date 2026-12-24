//! Zentra's process family and the Windows efficiency mode a long backtest sweep runs in.

/// Whether Windows is set to show animations (Settings, Accessibility, Visual effects).
#[cfg(windows)]
pub fn animations_on() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: i32 = 1;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    on != 0
}

#[cfg(not(windows))]
pub fn animations_on() -> bool {
    true
}

/// Puts child processes in efficiency mode while `on`, and hands them back to the system after.
pub fn set_power_saving(on: bool) {
    set_efficiency(on);
}

#[cfg(not(windows))]
fn set_efficiency(_on: bool) {}

#[cfg(windows)]
fn set_efficiency(on: bool) {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            GetCurrentProcessId, OpenProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
            PROCESS_SET_INFORMATION, ProcessPowerThrottling, SetProcessInformation,
        },
    };
    let Some(family) = process_family() else { return };
    // A zero control mask returns the choice to the system rather than forcing full speed.
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    let me = unsafe { GetCurrentProcessId() };
    for pid in family.into_iter().filter(|&p| p != me) {
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if h.is_null() {
                continue; // a child that exited since the snapshot
            }
            SetProcessInformation(
                h,
                ProcessPowerThrottling,
                (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            CloseHandle(h);
        }
    }
}

/// This process and every process under it; `None` when the system will not list processes.
#[cfg(windows)]
pub fn process_family() -> Option<Vec<u32>> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::GetCurrentProcessId,
        },
    };
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut parents = Vec::new();
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut entry) != 0;
        while more {
            parents.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);

        let mut family = vec![GetCurrentProcessId()];
        loop {
            let before = family.len();
            for &(pid, parent) in &parents {
                if family.contains(&parent) && !family.contains(&pid) {
                    family.push(pid);
                }
            }
            if family.len() == before {
                break;
            }
        }
        Some(family)
    }
}

/// Processor time of the process family so far.
#[cfg(not(windows))]
pub fn cpu_ms() -> Option<f64> {
    None
}

/// Processor time of the process family so far.
#[cfg(windows)]
pub fn cpu_ms() -> Option<f64> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{
            GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    };
    fn ticks(f: FILETIME) -> u64 {
        (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
    }
    let family = process_family()?;
    unsafe {
        let me = GetCurrentProcessId();
        let mut total: u64 = 0;
        for pid in family {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                if pid == me {
                    return None;
                }
                continue;
            }
            let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
            let ok = GetProcessTimes(h, &mut created, &mut exited, &mut kernel, &mut user) != 0;
            CloseHandle(h);
            if ok {
                total += ticks(kernel) + ticks(user);
            } else if pid == me {
                return None;
            }
        }
        Some(total as f64 / 10_000.0)
    }
}

/// This process's own memory in MB; 0 where it cannot be read.
pub fn memory_mb() -> u64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
            Threading::GetCurrentProcess,
        };
        let mut c: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&mut c as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(), size) } != 0 {
            return c.PrivateUsage as u64 >> 20;
        }
    }
    0
}
