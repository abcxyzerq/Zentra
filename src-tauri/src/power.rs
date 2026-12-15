//! Zentra's process family (this process and the WebView2 processes under it), and the
//! Windows efficiency mode a long backtest sweep runs it in.

/// Puts Zentra's WebView2 processes in efficiency mode while `on`, and hands them back to the
/// system after. At full clocks a sweep holds a laptop CPU at its thermal limit; efficiency mode
/// keeps it well below at about a third less throughput.
#[tauri::command]
pub fn power_saving(on: bool) {
    set_efficiency(on);
}

#[cfg(not(windows))]
fn set_efficiency(_on: bool) {}

#[cfg(windows)]
fn set_efficiency(on: bool) {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            GetCurrentProcessId, OpenProcess, ProcessPowerThrottling, SetProcessInformation, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION,
        },
    };
    let Some(family) = family() else { return };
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
pub fn family() -> Option<Vec<u32>> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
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
