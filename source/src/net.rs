//! Network control with Windows' own firewall and QoS policies. No driver.
use crate::ram::{key, PROTECTED};
use std::{collections::BTreeMap, os::windows::process::CommandExt, process::Command};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const HIDDEN: u32 = 0x0800_0000;

/// Values travel as environment variables, so a file name can never become script.
fn powershell(script: &str, vars: &[(&str, &str)]) -> Result<(), String> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("$ErrorActionPreference='Stop'; {script}")])
        .envs(vars.iter().copied()).creation_flags(HIDDEN).output().map_err(|e| e.to_string())?;
    if out.status.success() { return Ok(()); }
    let text = String::from_utf8_lossy(&out.stderr);
    if text.contains("denied") { return Err("Run Toxic as administrator for network controls.".into()); }
    Err(text.lines().next().unwrap_or("Windows refused the change.").to_string())
}

#[derive(serde::Serialize, Default)]
pub struct App { name: String, path: String, pids: Vec<u32>, down: u64, up: u64 }

#[derive(serde::Serialize)]
pub struct Net { traced: bool, apps: Vec<App> }

/// Apps holding connections or moving data.
#[tauri::command]
pub async fn net_apps() -> Result<Net, String> {
    let out = Command::new("netstat").arg("-ano").creation_flags(HIDDEN).output().map_err(|e| e.to_string())?;
    let rates = crate::traffic::take();
    let mut pids: Vec<u32> = String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.contains("ESTABLISHED"))
        .filter_map(|l| l.split_whitespace().last()?.parse().ok()).collect();
    if let Some(r) = &rates { pids.extend(r.keys()); }
    pids.sort_unstable();
    pids.dedup();
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    let mut apps: BTreeMap<String, App> = BTreeMap::new();
    for pid in pids {
        let Some(process) = sys.process(Pid::from_u32(pid)) else { continue };
        let Some(path) = process.exe() else { continue };
        let name = process.name().to_string_lossy().trim_end_matches(".exe").to_string();
        if PROTECTED.contains(&key(&name).as_str()) || key(&name) == "svchost" { continue; }
        let app = apps.entry(key(&name)).or_insert_with(|| App { name, path: path.display().to_string(), ..Default::default() });
        app.pids.push(pid);
        if let Some((d, u)) = rates.as_ref().and_then(|r| r.get(&pid)) { app.down += d; app.up += u; }
    }
    Ok(Net { traced: rates.is_some(), apps: apps.into_values().collect() })
}

fn capture(script: &str, path: &str) -> String {
    Command::new("powershell").args(["-NoProfile", "-STA", "-Command", script]).env("TX_PATH", path)
        .creation_flags(HIDDEN).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// "description|version|icon as base64 PNG" for an executable.
#[tauri::command]
pub async fn app_info(path: String) -> String {
    capture("[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Drawing; $v=(Get-Item -LiteralPath $env:TX_PATH).VersionInfo; $m=New-Object IO.MemoryStream; [Drawing.Icon]::ExtractAssociatedIcon($env:TX_PATH).ToBitmap().Save($m,[Drawing.Imaging.ImageFormat]::Png); \"$($v.FileDescription)|$($v.ProductVersion)|$([Convert]::ToBase64String($m.ToArray()))\"", &path)
}

#[tauri::command]
pub async fn pick_exe() -> String {
    capture("Add-Type -AssemblyName System.Windows.Forms; $d=New-Object Windows.Forms.OpenFileDialog; $d.Filter='Programs|*.exe'; if($d.ShowDialog() -eq 'OK'){$d.FileName}", "")
}

fn allowed(name: &str, whitelist: &[String]) -> Result<(), String> {
    let k = key(name);
    if PROTECTED.contains(&k.as_str()) || whitelist.iter().any(|w| key(w) == k) {
        return Err(format!("{name} is protected or whitelisted."));
    }
    Ok(())
}

#[tauri::command]
pub async fn suspend(name: String, path: String, on: bool, whitelist: Vec<String>) -> Result<(), String> {
    let rule = format!("Toxic suspend {}", key(&name));
    if !on { return powershell("Remove-NetFirewallRule -DisplayName $env:TX_RULE", &[("TX_RULE", &rule)]); }
    allowed(&name, &whitelist)?;
    powershell("foreach($d in 'Inbound','Outbound'){New-NetFirewallRule -DisplayName $env:TX_RULE -Group Toxic -Direction $d -Program $env:TX_PATH -Action Block | Out-Null}",
        &[("TX_RULE", &rule), ("TX_PATH", &path)])
}

/// Upload limit in Mbit/s; 0 removes it. Policies live in ActiveStore, so a reboot clears them.
#[tauri::command]
pub async fn upload_limit(name: String, mbit: f64, whitelist: Vec<String>) -> Result<(), String> {
    let policy = format!("Toxic {}", key(&name));
    let exe = format!("{}.exe", key(&name));
    let remove = "Get-NetQosPolicy -PolicyStore ActiveStore | Where-Object Name -eq $env:TX_NAME | Remove-NetQosPolicy -PolicyStore ActiveStore -Confirm:$false";
    if !(mbit > 0.0) { return powershell(remove, &[("TX_NAME", &policy)]); }
    allowed(&name, &whitelist)?;
    let rate = ((mbit * 1_000_000.0) as u64).to_string();
    powershell(&format!("{remove}; New-NetQosPolicy -Name $env:TX_NAME -AppPathNameMatchCondition $env:TX_EXE -ThrottleRateActionBitsPerSecond ([uint64]$env:TX_RATE) -PolicyStore ActiveStore | Out-Null"),
        &[("TX_NAME", &policy), ("TX_EXE", &exe), ("TX_RATE", &rate)])
}

#[tauri::command]
pub async fn block_updates(on: bool) -> Result<(), String> {
    let remove = "Get-NetFirewallRule -DisplayName 'Toxic updates' -ErrorAction SilentlyContinue | Remove-NetFirewallRule";
    if !on { return powershell(remove, &[]); }
    powershell("foreach($s in 'wuauserv','DoSvc'){New-NetFirewallRule -DisplayName 'Toxic updates' -Group Toxic -Direction Outbound -Program \"$env:SystemRoot\\System32\\svchost.exe\" -Service $s -Action Block | Out-Null}", &[])
}

/// Lifts everything Toxic has set. Also runs at start and exit, which covers a crash.
pub fn lift_all() -> Result<(), String> {
    powershell("Get-NetFirewallRule -Group Toxic -ErrorAction SilentlyContinue | Remove-NetFirewallRule; Get-NetQosPolicy -PolicyStore ActiveStore | Where-Object Name -like 'Toxic *' | Remove-NetQosPolicy -PolicyStore ActiveStore -Confirm:$false", &[])
}

#[tauri::command]
pub async fn reset_limits() -> Result<(), String> { lift_all() }
