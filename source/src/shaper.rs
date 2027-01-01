//! Download and upload limits through the WinDivert driver. The driver is open only while a limit or priority is set.
use crate::{limits::{parse, Rule, Shaper}, ram::{key, PROTECTED}};
use std::{cmp::Reverse, collections::{BinaryHeap, HashMap}, ffi::c_void, os::windows::process::CommandExt,
    sync::{Arc, Condvar, LazyLock, Mutex, atomic::{AtomicBool, Ordering}}, thread, time::{Duration, Instant}};
use sysinfo::{ProcessesToUpdate, System};

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> *const c_void;
    fn GetLastError() -> u32;
}
#[link(name = "iphlpapi")]
extern "system" {
    fn GetExtendedTcpTable(table: *mut u32, size: *mut u32, order: i32, family: u32, class: u32, reserved: u32) -> u32;
    fn GetExtendedUdpTable(table: *mut u32, size: *mut u32, order: i32, family: u32, class: u32, reserved: u32) -> u32;
}

type Addr = [u64; 10]; // WINDIVERT_ADDRESS, 80 bytes; Outbound is bit 17 of the second word
#[derive(Clone, Copy)]
struct Api {
    open: unsafe extern "system" fn(*const u8, i32, i16, u64) -> isize,
    recv: unsafe extern "system" fn(isize, *mut u8, u32, *mut u32, *mut Addr) -> i32,
    send: unsafe extern "system" fn(isize, *const u8, u32, *mut u32, *const Addr) -> i32,
    shutdown: unsafe extern "system" fn(isize, i32) -> i32,
    close: unsafe extern "system" fn(isize) -> i32,
    param: unsafe extern "system" fn(isize, i32, u64) -> i32,
}

fn load() -> Result<Api, String> {
    let dll = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("WinDivert.dll");
    let wide: Vec<u16> = dll.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    unsafe {
        let m = LoadLibraryW(wide.as_ptr());
        if m == 0 { return Err("WinDivert.dll is missing. Keep it next to toxic.exe.".into()); }
        macro_rules! f { ($n:literal) => {{ let p = GetProcAddress(m, concat!($n, "\0").as_ptr());
            if p.is_null() { return Err("Wrong WinDivert.dll.".into()); } std::mem::transmute(p) }} }
        Ok(Api { open: f!("WinDivertOpen"), recv: f!("WinDivertRecv"), send: f!("WinDivertSend"),
            shutdown: f!("WinDivertShutdown"), close: f!("WinDivertClose"), param: f!("WinDivertSetParam") })
    }
}

#[derive(Default)]
struct State { shaper: Shaper, status: String }
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static PORTS: LazyLock<Mutex<HashMap<(bool, u16), String>>> = LazyLock::new(Default::default);
static QUIT: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

struct Queue { heap: BinaryHeap<Reverse<(Instant, u64, Vec<u8>, Addr)>>, done: bool }
struct Handle { api: Api, h: isize, queue: Mutex<Queue>, wake: Condvar }
impl Drop for Handle { fn drop(&mut self) { unsafe { (self.api.close)(self.h); } } }
impl Handle {
    fn send(&self, p: &[u8], a: &Addr) { let mut n = 0; unsafe { (self.api.send)(self.h, p.as_ptr(), p.len() as u32, &mut n, a); } }
}

fn receive(d: Arc<Handle>) {
    let mut buf = vec![0u8; 0xFFFF + 40];
    let mut seq = 0u64;
    loop {
        let (mut len, mut addr) = (0u32, [0u64; 10]);
        if unsafe { (d.api.recv)(d.h, buf.as_mut_ptr(), buf.len() as u32, &mut len, &mut addr) } == 0 { break; }
        let packet = &buf[..len as usize];
        let out = (addr[1] >> 17) & 1 == 1;
        let app = parse(packet, out).and_then(|k| PORTS.lock().ok()?.get(&k).cloned()).unwrap_or_default();
        let now = Instant::now();
        let Some(at) = STATE.lock().map(|mut s| s.shaper.plan(&app, out, packet.len(), now)).unwrap_or(Some(now)) else { continue };
        if at <= now { d.send(packet, &addr); continue; }
        if let Ok(mut q) = d.queue.lock() { seq += 1; q.heap.push(Reverse((at, seq, packet.to_vec(), addr))); d.wake.notify_one(); }
    }
    if let Ok(mut q) = d.queue.lock() { q.done = true; d.wake.notify_one(); }
}

fn release(d: Arc<Handle>) {
    let Ok(mut q) = d.queue.lock() else { return };
    loop {
        let now = Instant::now();
        while q.heap.peek().is_some_and(|Reverse(p)| p.0 <= now || q.done) {
            if let Some(Reverse((_, _, p, a))) = q.heap.pop() { d.send(&p, &a); }
        }
        if q.done { return; }
        let wait = q.heap.peek().map_or(Duration::from_millis(100), |Reverse(p)| p.0 - now);
        let Ok((next, _)) = d.wake.wait_timeout(q, wait) else { return };
        q = next;
    }
}

struct Open { d: Arc<Handle>, threads: [thread::JoinHandle<()>; 2] }
impl Open {
    fn new() -> Result<Open, String> {
        let api = load()?;
        let h = unsafe { (api.open)(b"!loopback and (tcp or udp)\0".as_ptr(), 0, 0, 0) };
        if h == -1 {
            return Err(match unsafe { GetLastError() } {
                5 => "Run Toxic as administrator to use limits.".into(),
                2 => "WinDivert64.sys is missing. Keep it next to toxic.exe.".into(),
                e => format!("WinDivert could not start (error {e}). Antivirus or Windows may have blocked it."),
            });
        }
        unsafe { (api.param)(h, 0, 8192); (api.param)(h, 2, 32 << 20); }
        let d = Arc::new(Handle { api, h, queue: Mutex::new(Queue { heap: BinaryHeap::new(), done: false }), wake: Condvar::new() });
        let (a, b) = (d.clone(), d.clone());
        Ok(Open { d, threads: [thread::spawn(move || receive(a)), thread::spawn(move || release(b))] })
    }
    /// Stops capture, sends what is waiting, closes the handle and unloads the driver.
    fn close(self) {
        unsafe { (self.d.api.shutdown)(self.d.h, 1); }
        for t in self.threads { let _ = t.join(); }
        drop(self.d);
        let _ = std::process::Command::new("sc").args(["stop", "WinDivert"]).creation_flags(0x0800_0000).output();
    }
}

fn ports(pids: &HashMap<u32, String>) -> HashMap<(bool, u16), String> {
    let mut map = HashMap::new();
    // tcp?, address family, table class, words per row, port word, pid word
    for (tcp, family, class, width, port, pid) in [(true, 2, 5, 6, 2, 5), (true, 23, 5, 14, 5, 13), (false, 2, 1, 3, 1, 2), (false, 23, 1, 7, 5, 6)] {
        let get = if tcp { GetExtendedTcpTable } else { GetExtendedUdpTable };
        let mut size = 0u32;
        unsafe { get(std::ptr::null_mut(), &mut size, 0, family, class, 0) };
        let mut table = vec![0u32; size as usize / 4 + 256];
        size = (table.len() * 4) as u32;
        if unsafe { get(table.as_mut_ptr(), &mut size, 0, family, class, 0) } != 0 { continue; }
        for row in table[1..].chunks_exact(width).take(table[0] as usize) {
            if let Some(name) = pids.get(&row[pid]) { map.insert((tcp, (row[port] as u16).swap_bytes()), name.clone()); }
        }
    }
    map
}

fn manage() {
    const ANTICHEAT: &[&str] = &["vgc", "vgtray", "easyanticheat", "easyanticheat_eos", "beservice", "faceitservice", "faceitclient"];
    let mut sys = System::new();
    let mut open: Option<Open> = None;
    while !QUIT.load(Ordering::SeqCst) {
        let want = STATE.lock().map(|s| s.shaper.rules.values().any(|r| r.down > 0.0 || r.up > 0.0 || r.prio != 1)).unwrap_or(false);
        let mut status = String::new();
        if want {
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let pids: HashMap<u32, String> = sys.processes().iter().map(|(p, i)| (p.as_u32(), key(&i.name().to_string_lossy()))).collect();
            if let Some(found) = pids.values().find(|n| ANTICHEAT.contains(&n.as_str())) {
                status = format!("Limits and priority are paused: anti-cheat is running ({found}).");
                if let Some(o) = open.take() { o.close(); }
            } else {
                let map = ports(&pids);
                if let Ok(mut p) = PORTS.lock() { *p = map; }
                if open.is_none() { match Open::new() { Ok(o) => open = Some(o), Err(e) => status = e } }
            }
        } else if let Some(o) = open.take() { o.close(); }
        if let Ok(mut s) = STATE.lock() { s.status = status; }
        thread::sleep(Duration::from_millis(500));
    }
    if let Some(o) = open.take() { o.close(); }
    RUNNING.store(false, Ordering::SeqCst);
}

pub fn start() { RUNNING.store(true, Ordering::SeqCst); thread::spawn(manage); }

pub fn stop() {
    QUIT.store(true, Ordering::SeqCst);
    for _ in 0..40 { if !RUNNING.load(Ordering::SeqCst) { break; } thread::sleep(Duration::from_millis(50)); }
}

pub fn status() -> String { STATE.lock().map(|s| s.status.clone()).unwrap_or_default() }

pub fn clear() { if let Ok(mut s) = STATE.lock() { s.shaper = Shaper::default(); } }

/// Replaces every limit and priority with what the screen holds.
#[tauri::command]
pub fn set_rules(rules: Vec<Rule>, others: f64, whitelist: Vec<String>) -> Result<(), String> {
    let mut s = STATE.lock().map_err(|e| e.to_string())?;
    s.shaper.exempt = PROTECTED.iter().copied().chain(["svchost"]).map(String::from).chain(whitelist.iter().map(|w| key(w))).collect();
    s.shaper.rules = rules.into_iter().map(|r| (key(&r.name), r)).collect();
    s.shaper.others = others;
    Ok(())
}
