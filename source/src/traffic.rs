//! Per-app byte counts from Windows event tracing (TCP and UDP). Needs administrator.
use ferrisetw::{parser::Parser, provider::Provider, schema_locator::SchemaLocator, trace::UserTrace, EventRecord};
use std::{collections::HashMap, os::windows::process::CommandExt, sync::{LazyLock, Mutex, atomic::{AtomicBool, Ordering}}, time::Instant};

type Counts = (HashMap<u32, (u64, u64)>, Instant);
static COUNTS: LazyLock<Mutex<Counts>> = LazyLock::new(|| Mutex::new((HashMap::new(), Instant::now())));
static ON: AtomicBool = AtomicBool::new(false);

/// Trace sessions outlive their process, so stop ours by name.
pub fn stop() {
    let _ = std::process::Command::new("logman").args(["stop", "ToxicNet", "-ets"]).creation_flags(0x0800_0000).output();
}

pub fn start() {
    stop();
    let callback = |record: &EventRecord, locator: &SchemaLocator| {
        let sent = match record.event_id() { 10 | 26 | 42 | 58 => true, 11 | 27 | 43 | 59 => false, _ => return };
        let Ok(schema) = locator.event_schema(record) else { return };
        let parser = Parser::create(record, &schema);
        let (Ok(pid), Ok(size)) = (parser.try_parse::<u32>("PID"), parser.try_parse::<u32>("size")) else { return };
        if let Ok(mut c) = COUNTS.lock() {
            let entry = c.0.entry(pid).or_default();
            if sent { entry.1 += size as u64 } else { entry.0 += size as u64 }
        }
    };
    let provider = Provider::by_guid(0x7dd42a49_5329_4832_8dfd_43d979153a88_u128).add_callback(callback).build();
    if let Ok(trace) = UserTrace::new().named("ToxicNet".to_string()).enable(provider).start_and_process() {
        ON.store(true, Ordering::Relaxed);
        std::mem::forget(trace); // runs until stop()
    }
}

/// Bytes per second (down, up) by process since the last call, or None when not tracing.
pub fn take() -> Option<HashMap<u32, (u64, u64)>> {
    if !ON.load(Ordering::Relaxed) { return None; }
    let mut c = COUNTS.lock().ok()?;
    let secs = c.1.elapsed().as_secs_f64().max(0.5);
    c.1 = Instant::now();
    Some(std::mem::take(&mut c.0).into_iter().map(|(p, (d, u))| (p, ((d as f64 / secs) as u64, (u as f64 / secs) as u64))).collect())
}
