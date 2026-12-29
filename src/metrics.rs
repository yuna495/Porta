//! Diagnostic process counters; measurement is opt-in, never part of the resident loop.
use serde::Serialize;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::{
    Foundation::*,
    System::{ProcessStatus::*, Threading::*},
    UI::WindowsAndMessaging::*,
};
#[link(name = "user32")]
extern "system" {
    fn GetGuiResources(process: HANDLE, flags: u32) -> u32;
}
#[derive(Serialize)]
pub struct Sample {
    pub phase: String,
    pub private_bytes: usize,
    pub working_set: usize,
    pub private_working_set: Option<usize>,
    pub gdi_objects: u32,
    pub user_objects: u32,
    pub cpu_100ns: u64,
    pub manager_visible: bool,
    pub launcher_visible: bool,
}
unsafe fn visible_windows(process: HANDLE) -> (bool, bool) {
    let pid = GetProcessId(process);
    let class: Vec<u16> = "PortaNative".encode_utf16().chain(Some(0)).collect();
    let mut after = std::ptr::null_mut();
    let (mut manager, mut launcher) = (false, false);
    loop {
        let hwnd = FindWindowExW(
            std::ptr::null_mut(),
            after,
            class.as_ptr(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            break;
        }
        let mut owner = 0;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner == pid && IsWindowVisible(hwnd) != 0 {
            if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0 {
                launcher = true;
            } else {
                manager = true;
            }
        }
        after = hwnd;
    }
    (manager, launcher)
}
pub unsafe fn sample(process: HANDLE, phase: &str) -> Sample {
    let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
    counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    GetProcessMemoryInfo(
        process,
        &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
        counters.cb,
    );
    let (mut create, mut exit, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) =
        (zeroed(), zeroed(), zeroed(), zeroed());
    GetProcessTimes(process, &mut create, &mut exit, &mut kernel, &mut user);
    let time = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    let (manager_visible, launcher_visible) = visible_windows(process);
    Sample {
        phase: phase.into(),
        private_bytes: counters.PrivateUsage,
        working_set: counters.WorkingSetSize,
        private_working_set: None,
        gdi_objects: GetGuiResources(process, 0),
        user_objects: GetGuiResources(process, 1),
        cpu_100ns: time(kernel) + time(user),
        manager_visible,
        launcher_visible,
    }
}
pub unsafe fn current(phase: &str) -> Sample {
    sample(GetCurrentProcess(), phase)
}
pub unsafe fn measure_command(args: &[String]) {
    let Some(pid) = args.get(2).and_then(|s| s.parse::<u32>().ok()) else {
        return;
    };
    let Some(output) = args.get(3) else { return };
    let phase = args.get(4).map(String::as_str).unwrap_or("sample");
    let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
    if process.is_null() {
        return;
    }
    let mut measurement = sample(process, phase);
    // Query the same resident-page shared bit for both versions, from a separate process.
    let mut data = vec![0usize; 131072];
    if QueryWorkingSet(
        process,
        data.as_mut_ptr() as *mut _,
        (data.len() * size_of::<usize>()) as u32,
    ) != 0
    {
        let count = data[0].min(data.len() - 1);
        let private = data[1..1 + count]
            .iter()
            .filter(|&&page| page & (1 << 8) == 0)
            .count();
        measurement.private_working_set = Some(private * 4096);
    }
    CloseHandle(process);
    let _ = std::fs::write(output, serde_json::to_vec_pretty(&measurement).unwrap());
}
