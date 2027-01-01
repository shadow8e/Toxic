//! Real RAM cleaning. Trims one process at a time so whitelisted apps can be skipped.
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA};
use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};

#[link(name = "ntdll")]
extern "system" {
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, thread: u8, was: *mut u8) -> i32;
    fn NtSetSystemInformation(class: i32, info: *const u32, len: u32) -> i32;
}

pub const PROTECTED: &[&str] = &["system", "registry", "smss", "csrss", "wininit", "winlogon", "services", "lsass",
    "dwm", "audiodg", "memory compression", "msmpeng", "vgc", "vgtray", "easyanticheat", "easyanticheat_eos",
    "beservice", "toxic", "msedgewebview2", "explorer"];

pub fn key(name: &str) -> String {
    let n = name.to_lowercase();
    n.strip_suffix(".exe").map(str::to_owned).unwrap_or(n)
}

fn processes() -> System {
    let mut s = System::new();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    s
}

/// True when Windows reports a full-screen app, game or presentation.
pub fn game_running() -> bool {
    let mut state = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    hr >= 0 && matches!(state, 2..=4)
}

unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> i32 {
    if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (*(out as *mut Vec<u32>)).push(pid);
    }
    1
}

#[tauri::command]
pub async fn open_apps() -> Vec<String> {
    let mut pids: Vec<u32> = Vec::new();
    unsafe { EnumWindows(Some(collect), &mut pids as *mut _ as LPARAM) };
    let sys = processes();
    let mut names: Vec<String> = sys.processes().iter()
        .filter(|(pid, _)| pids.contains(&pid.as_u32()))
        .map(|(_, p)| p.name().to_string_lossy().trim_end_matches(".exe").to_string())
        .filter(|n| !PROTECTED.contains(&key(n).as_str()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

#[tauri::command]
pub async fn ram_clean(deep: bool, whitelist: Vec<String>) -> Result<String, String> {
    if game_running() {
        return Err("A full-screen app or game is running, so RAM clean is locked.".into());
    }
    let skip: Vec<String> = whitelist.iter().map(|n| key(n)).collect();
    let mut sys = processes();
    sys.refresh_memory();
    let before = sys.used_memory();
    let (mut done, mut kept) = (0, 0);
    for (pid, p) in sys.processes() {
        let name = key(&p.name().to_string_lossy());
        if skip.contains(&name) { kept += 1; continue; }
        if PROTECTED.contains(&name.as_str()) { continue; }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, pid.as_u32());
            if !h.is_null() {
                if K32EmptyWorkingSet(h) != 0 { done += 1; }
                CloseHandle(h);
            }
        }
    }
    let mut note = "";
    if deep {
        let mut was = 0;
        let command: u32 = 4; // purge the standby list
        let ok = unsafe {
            RtlAdjustPrivilege(13, 1, 0, &mut was) >= 0 && NtSetSystemInformation(80, &command, 4) >= 0
        };
        note = if ok { " Standby cache cleared." } else { " Deep clean needs Run as administrator." };
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    sys.refresh_memory();
    let freed = before.saturating_sub(sys.used_memory()) as f64 / 1_073_741_824.0;
    Ok(format!("Freed {freed:.1} GB. Trimmed {done} processes, skipped {kept} whitelisted.{note}"))
}

/// Visible windows belonging to the named apps.
pub fn windows_of(names: &[String]) -> Vec<isize> {
    unsafe extern "system" fn all(hwnd: HWND, out: LPARAM) -> i32 {
        if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
            (*(out as *mut Vec<isize>)).push(hwnd as isize);
        }
        1
    }
    let mut found: Vec<isize> = Vec::new();
    unsafe { EnumWindows(Some(all), &mut found as *mut _ as LPARAM) };
    let sys = processes();
    found.retain(|w| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(*w as HWND, &mut pid) };
        sys.process(sysinfo::Pid::from_u32(pid))
            .is_some_and(|p| names.iter().any(|n| key(n) == key(&p.name().to_string_lossy())))
    });
    found
}
