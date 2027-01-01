#![windows_subsystem = "windows"]
// Toxic: live figures and RAM cleaning. Other screens are still demo.
use std::{sync::Mutex, time::Instant};
mod ram;
mod net;
mod sys;
mod traffic;
mod limits;
mod shaper;
mod live;
use sysinfo::{Networks, System};

struct Mon { sys: System, net: Networks, last: Instant }

#[derive(serde::Serialize)]
struct Stats { cpu: f32, cores: usize, ram: u64, total: f64, down: f64, up: f64 }

#[tauri::command]
fn stats(state: tauri::State<Mutex<Mon>>) -> Result<Stats, String> {
    let mut m = state.lock().map_err(|e| e.to_string())?;
    m.sys.refresh_cpu_usage();
    m.sys.refresh_memory();
    m.net.refresh(true);
    let secs = m.last.elapsed().as_secs_f64().max(0.1);
    m.last = Instant::now();
    let (d, u) = m.net.iter().fold((0u64, 0u64), |a, (_, n)| (a.0 + n.received(), a.1 + n.transmitted()));
    let mbit = |b: u64| b as f64 * 8.0 / 1_000_000.0 / secs;
    let total = m.sys.total_memory().max(1);
    Ok(Stats {
        cpu: m.sys.global_cpu_usage(),
        cores: m.sys.cpus().len(),
        ram: m.sys.used_memory() * 100 / total,
        total: total as f64 / 1_073_741_824.0,
        down: mbit(d),
        up: mbit(u),
    })
}

// Every startup step goes to toxic-log.txt, so a silent exit leaves a trail.
fn log(msg: &str) {
    use std::io::Write;
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("toxic-log.txt")));
    let open = |p: std::path::PathBuf| std::fs::OpenOptions::new().create(true).append(true).open(p).ok();
    if let Some(mut f) = beside.and_then(open).or_else(|| open(std::env::temp_dir().join("toxic-log.txt"))) {
        let _ = writeln!(f, "{msg}");
    }
}

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: *const u8, text: *const u16, title: *const u16, flags: u32) -> i32;
}

fn fail(msg: &str) {
    log(msg);
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, title) = (wide(msg), wide("Toxic could not start"));
    unsafe { MessageBoxW(std::ptr::null(), text.as_ptr(), title.as_ptr(), 0x10) };
}

fn main() {
    log("--- Toxic 0.7.0 starting ---");
    std::panic::set_hook(Box::new(|info| fail(&info.to_string())));
    match tauri::webview_version() {
        Ok(v) => log(&format!("WebView2 {v}")),
        Err(e) => return fail(&format!("WebView2 runtime not found: {e}")),
    }
    let mon = Mon { sys: System::new(), net: Networks::new_with_refreshed_list(), last: Instant::now() };
    log("system figures ready");
    let result = tauri::Builder::default()
        .manage(Mutex::new(mon))
        .invoke_handler(tauri::generate_handler![stats, ram::open_apps, ram::ram_clean, sys::cleanup, sys::startup_list, sys::startup_set, sys::autostart, sys::close_apps, sys::ping, net::net_apps, net::suspend, shaper::set_rules, net::block_updates, net::reset_limits, net::app_info, net::pick_exe, live::hogs, live::gpu])
        .setup(|_| { log("window created"); std::thread::spawn(|| { let _ = net::lift_all(); traffic::start(); }); shaper::start(); Ok(()) })
        .on_page_load(|_, _| log("page loaded"))
        // The event loop never returns, so lift limits when the window closes.
        .on_window_event(|_, event| if let tauri::WindowEvent::Destroyed = event { shaper::stop(); traffic::stop(); let _ = net::lift_all(); })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        fail(&e.to_string());
    }
}
