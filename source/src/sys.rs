//! Cleanup, startup, boost and ping.
use crate::ram::{game_running, key, open_apps, windows_of, PROTECTED};
use std::{env, fs, path::{Path, PathBuf}, os::windows::process::CommandExt, time::{Duration, Instant, SystemTime}};
use windows_sys::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQueryRecycleBinW, SHQUERYRBINFO};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
use winreg::{enums::*, RegKey, RegValue};

fn dirs(id: &str) -> Vec<PathBuf> {
    let local = PathBuf::from(env::var("LOCALAPPDATA").unwrap_or_default());
    let win = PathBuf::from(env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()));
    match id {
        "temp" => vec![env::temp_dir()],
        "update" => vec![win.join("SoftwareDistribution\\Download")],
        "delivery" => vec![win.join("ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache")],
        "shader" => vec![local.join("D3DSCache"), local.join("NVIDIA\\DXCache"), local.join("AMD\\DxCache")],
        "thumbs" => vec![local.join("Microsoft\\Windows\\Explorer")],
        "crash" => vec![local.join("CrashDumps"), win.join("Minidump")],
        "prefetch" => vec![win.join("Prefetch")],
        "inet" => vec![local.join("Microsoft\\Windows\\INetCache")],
        "logs" => vec![win.join("Logs\\CBS"), win.join("Panther")],
        _ => vec![],
    }
}

/// Walks a folder without following links or junctions. Returns bytes found, or freed when deleting.
fn walk(dir: &Path, id: &str, delete: bool) -> u64 {
    let mut total = 0;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_symlink() { continue; }
        if kind.is_dir() {
            total += walk(&entry.path(), id, delete);
            if delete { let _ = fs::remove_dir(entry.path()); }
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if id == "thumbs" && !entry.file_name().to_string_lossy().starts_with("thumbcache_") { continue; }
        let recent = meta.modified().ok().and_then(|t| SystemTime::now().duration_since(t).ok())
            .map_or(true, |age| age < Duration::from_secs(86_400));
        if id == "temp" && recent { continue; }
        if !delete || fs::remove_file(entry.path()).is_ok() { total += meta.len(); }
    }
    total
}

fn bin_size() -> u64 {
    let mut info: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
    if unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) } >= 0 { info.i64Size as u64 } else { 0 }
}

#[tauri::command]
pub async fn cleanup(id: String, delete: bool) -> Result<u64, String> {
    if delete && game_running() { return Err("Locked while a full-screen app or game is running.".into()); }
    Ok(match id.as_str() {
        "bin" => {
            let size = bin_size();
            if delete && unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 7) } < 0 { 0 } else { size }
        }
        "dns" => {
            if delete { let _ = std::process::Command::new("ipconfig").arg("/flushdns").creation_flags(0x0800_0000).status(); }
            0
        }
        _ => dirs(&id).iter().map(|d| walk(d, &id, delete)).sum(),
    })
}

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

#[derive(serde::Serialize)]
pub struct Entry { name: String, path: String, on: bool, machine: bool }

fn hive(machine: bool) -> RegKey { RegKey::predef(if machine { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }) }

#[tauri::command]
pub fn startup_list() -> Vec<Entry> {
    let mut out = Vec::new();
    for machine in [false, true] {
        let Ok(run) = hive(machine).open_subkey(RUN) else { continue };
        let approved = hive(machine).open_subkey(APPROVED).ok();
        for (name, _) in run.enum_values().flatten() {
            let path: String = run.get_value(&name).unwrap_or_default();
            // Task Manager's switch: an odd first byte means turned off.
            let on = approved.as_ref().and_then(|k| k.get_raw_value(&name).ok())
                .map_or(true, |v| v.bytes.first().map_or(true, |b| b & 1 == 0));
            out.push(Entry { name, path, on, machine });
        }
    }
    out
}

#[tauri::command]
pub fn startup_set(name: String, machine: bool, on: bool) -> Result<(), String> {
    let (key, _) = hive(machine).create_subkey(APPROVED).map_err(|_| "Run Toxic as administrator to change this entry.".to_string())?;
    let mut bytes = vec![0u8; 12];
    bytes[0] = if on { 2 } else { 3 };
    key.set_raw_value(name, &RegValue { bytes, vtype: REG_BINARY }).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn autostart(on: Option<bool>) -> Result<bool, String> {
    let (run, _) = hive(false).create_subkey(RUN).map_err(|e| e.to_string())?;
    match on {
        Some(true) => {
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            run.set_value("Toxic", &format!("\"{}\"", exe.display())).map_err(|e| e.to_string())?;
        }
        Some(false) => { let _ = run.delete_value("Toxic"); }
        None => {}
    }
    Ok(run.get_value::<String, _>("Toxic").is_ok())
}

/// Asks the ticked apps to close, as clicking X would, so they can prompt to save.
#[tauri::command]
pub async fn close_apps(names: Vec<String>, whitelist: Vec<String>) -> Result<usize, String> {
    if game_running() { return Err("Locked while a full-screen app or game is running.".into()); }
    let skip: Vec<String> = whitelist.iter().map(|n| key(n)).collect();
    let open = open_apps().await;
    let targets: Vec<String> = names.into_iter()
        .filter(|n| open.contains(n) && !skip.contains(&key(n)) && !PROTECTED.contains(&key(n).as_str())).collect();
    let windows = windows_of(&targets);
    for w in &windows { unsafe { PostMessageW(*w as _, WM_CLOSE, 0, 0) }; }
    Ok(windows.len())
}

/// Time to open a TCP connection to 1.1.1.1, in milliseconds. None means it failed.
#[tauri::command]
pub async fn ping() -> Option<u64> {
    let start = Instant::now();
    let addr = std::net::SocketAddr::from(([1, 1, 1, 1], 443));
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(1500)).ok()?;
    Some(start.elapsed().as_millis() as u64)
}
