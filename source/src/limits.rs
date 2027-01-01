//! Pure limiting rules: which packet waits, and for how long. No Windows calls, so it can be tested anywhere.
use std::{collections::{HashMap, HashSet}, time::{Duration, Instant}};

const MAX_WAIT: Duration = Duration::from_millis(500);
const BUSY_BYTES: u64 = 50_000; // per second: an app counts as "using the network"

#[derive(Clone, Default, PartialEq, serde::Deserialize)]
pub struct Rule { pub name: String, pub down: f64, pub up: f64, pub prio: u8 } // Mbit/s; prio 0 low .. 3 critical, 1 normal

/// (is_tcp, local port) and length of a TCP or UDP packet.
pub fn parse(p: &[u8], out: bool) -> Option<(bool, u16)> {
    let (proto, at) = match p.first()? >> 4 {
        4 if p.len() >= 20 && u16::from_be_bytes([p[6], p[7]]) & 0x1fff == 0 => (p[9], (p[0] & 15) as usize * 4),
        6 if p.len() >= 40 => (p[6], 40),
        _ => return None,
    };
    if !(proto == 6 || proto == 17) || p.len() < at + 4 { return None; }
    let i = if out { at } else { at + 2 };
    Some((proto == 6, u16::from_be_bytes([p[i], p[i + 1]])))
}

#[derive(Default)]
pub struct Shaper {
    pub rules: HashMap<String, Rule>,
    pub exempt: HashSet<String>,
    pub others: f64,
    next: HashMap<(String, bool), Instant>,
    seen: HashMap<String, (Instant, u64, Option<Instant>)>, // window start, bytes, busy until
}

impl Shaper {
    fn prio(&self, app: &str) -> u8 { self.rules.get(app).map_or(1, |r| r.prio) }

    /// When to send this packet, or None to drop it (the sender then slows down).
    pub fn plan(&mut self, app: &str, out: bool, len: usize, now: Instant) -> Option<Instant> {
        if app.is_empty() || self.exempt.contains(app) { return Some(now); }
        let s = self.seen.entry(app.to_string()).or_insert((now, 0, None));
        if now.duration_since(s.0) >= Duration::from_secs(1) { *s = (now, 0, s.2); }
        s.1 += len as u64;
        if s.1 >= BUSY_BYTES { s.2 = Some(now + Duration::from_secs(2)); }

        let mine = self.prio(app);
        let outranked = self.seen.iter().any(|(a, s)| s.2.is_some_and(|t| t > now) && self.prio(a) > mine);
        let own = self.rules.get(app).map_or(0.0, |r| if out { r.up } else { r.down });
        let mut buckets = Vec::new();
        if own > 0.0 { buckets.push(((app.to_string(), out), own)); }
        if outranked && self.others > 0.0 { buckets.push(((String::new(), out), self.others)); } // shared by all outranked apps

        let at = buckets.iter().filter_map(|b| self.next.get(&b.0)).fold(now, |a, &t| a.max(t));
        if at - now > MAX_WAIT { return None; }
        for (key, mbit) in buckets {
            self.next.insert(key, at + Duration::from_secs_f64(len as f64 / (mbit * 125_000.0)));
        }
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(name: &str, down: f64, prio: u8) -> (String, Rule) { (name.into(), Rule { name: name.into(), down, up: 0.0, prio }) }

    /// Offers 1500-byte packets every millisecond (12 Mbit/s) and returns the Mbit/s let through.
    fn run(s: &mut Shaper, apps: &[&str]) -> Vec<f64> {
        let t0 = Instant::now();
        let mut got = vec![0u64; apps.len()];
        for ms in 0..10_000 {
            let now = t0 + Duration::from_millis(ms);
            for (i, a) in apps.iter().enumerate() {
                if s.plan(a, false, 1500, now).is_some_and(|at| at < t0 + Duration::from_secs(10)) { got[i] += 1500; }
            }
        }
        got.iter().map(|&b| b as f64 * 8.0 / 10.0 / 1e6).collect()
    }

    #[test] fn own_limit_holds() {
        let mut s = Shaper { rules: [rule("a", 2.0, 1)].into(), ..Default::default() };
        let r = run(&mut s, &["a", "b"]);
        assert!((r[0] - 2.0).abs() < 0.1 && (r[1] - 12.0).abs() < 0.1, "{r:?}");
    }
    #[test] fn priority_caps_others_only() {
        let mut s = Shaper { rules: [rule("game", 0.0, 2)].into(), others: 1.0, ..Default::default() };
        let r = run(&mut s, &["game", "b", "c"]);
        assert!(r[0] > 11.9 && r[1] + r[2] < 1.4, "{r:?}");
    }
    #[test] fn idle_priority_app_caps_nothing() {
        let mut s = Shaper { rules: [rule("game", 0.0, 3)].into(), others: 1.0, ..Default::default() };
        assert!(run(&mut s, &["b"])[0] > 11.9);
    }
    #[test] fn exempt_is_untouched() {
        let mut s = Shaper { rules: [rule("a", 1.0, 1)].into(), exempt: ["a".to_string()].into(), ..Default::default() };
        assert!(run(&mut s, &["a"])[0] > 11.9);
    }
    #[test] fn parses_ports() {
        let mut p = [0u8; 28]; p[0] = 0x45; p[9] = 6; p[20..24].copy_from_slice(&[0, 80, 1, 0]);
        assert_eq!(parse(&p, true), Some((true, 80)));
        assert_eq!(parse(&p, false), Some((true, 256)));
        assert_eq!(parse(&p[..3], true), None);
    }
}
