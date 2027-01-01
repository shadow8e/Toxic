//! Figures for the Home screen: the heaviest apps and the graphics card.
use std::{collections::HashMap, os::windows::process::CommandExt, sync::{LazyLock, Mutex}};
use sysinfo::{ProcessesToUpdate, System};
static SYS: LazyLock<Mutex<System>> = LazyLock::new(|| Mutex::new(System::new()));

#[derive(Default, serde::Serialize)]
pub struct Hog { name: String, cpu: f32, ram: u64, disk: u64, fixed: bool }

#[tauri::command]
pub async fn hogs() -> Vec<Hog> {
    let Ok(mut s) = SYS.lock() else { return vec![] };
    s.refresh_processes(ProcessesToUpdate::All, true);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let mut map: HashMap<String, Hog> = HashMap::new();
    for p in s.processes().values() {
        let name = p.name().to_string_lossy().trim_end_matches(".exe").to_string();
        let key = crate::ram::key(&name);
        let h = map.entry(key.clone()).or_default();
        h.fixed = crate::ram::PROTECTED.contains(&key.as_str()) || key == "svchost";
        h.name = name;
        h.cpu += p.cpu_usage() / cores;
        h.ram += p.memory() / 1_048_576;
        let d = p.disk_usage();
        h.disk += d.read_bytes + d.written_bytes;
    }
    map.into_values().collect()
}

/// "name, load %, used MB, total MB, temperature, driver" from NVIDIA's own tool; None on other cards.
#[tauri::command]
pub async fn gpu() -> Option<String> {
    let out = std::process::Command::new("nvidia-smi")
        .args(["--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,driver_version", "--format=csv,noheader,nounits"])
        .creation_flags(0x0800_0000).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").to_string())
}
