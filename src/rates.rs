//! Exchange rates from the free, key-less currency-api by fawazahmed0 (updated daily).
//! Only this one download ever leaves the machine; sheet contents never do.

use crate::storage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

const URLS: [&str; 2] = [
    "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.min.json",
    "https://latest.currency-api.pages.dev/v1/currencies/usd.min.json",
];
const REFRESH: i64 = 6 * 3600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rates {
    /// Day the rates were published.
    pub date: String,
    /// Units of each currency per US dollar.
    pub usd: HashMap<String, f64>,
    /// When we downloaded them, in Unix seconds.
    #[serde(default)]
    pub fetched: i64,
}

pub enum Update {
    Rates(Rates),
    Failed(String),
}

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn parse(json: &str) -> Result<Rates, String> {
    let mut r: Rates = serde_json::from_str(json).map_err(|e| e.to_string())?;
    r.usd.retain(|_, v| v.is_finite() && *v > 0.0);
    if r.usd.len() < 20 {
        return Err("incomplete exchange rates".into());
    }
    Ok(r)
}

pub fn load_cached(dir: &Path) -> Option<Rates> {
    parse(&std::fs::read_to_string(dir.join("rates.json")).ok()?).ok()
}

fn download() -> Result<Rates, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build();
    let agent: ureq::Agent = config.into();
    let mut error = String::new();
    for url in URLS {
        let body = agent.get(url).call().and_then(|mut r| r.body_mut().read_to_string());
        match body.map_err(|e| e.to_string()).and_then(|b| parse(&b)) {
            Ok(mut r) => {
                r.fetched = now();
                return Ok(r);
            }
            Err(e) => error = e,
        }
    }
    Err(error)
}

/// Keeps rates fresh in the background until the receiver goes away.
pub fn spawn(dir: PathBuf, fetched: i64, notify: impl Fn() + Send + 'static) -> Receiver<Update> {
    let (tx, rx): (Sender<Update>, _) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut last = fetched;
        loop {
            let mut wait = 1800;
            // A clock that was set back must not block updates.
            if !(0..REFRESH).contains(&(now() - last)) {
                let update = match download() {
                    Ok(r) => {
                        last = r.fetched;
                        if let Ok(text) = serde_json::to_string(&r) {
                            let _ = storage::write_atomic(&dir.join("rates.json"), &text);
                        }
                        Update::Rates(r)
                    }
                    Err(e) => {
                        wait = 300;
                        Update::Failed(e)
                    }
                };
                if tx.send(update).is_err() {
                    return;
                }
                notify();
            }
            std::thread::sleep(Duration::from_secs(wait));
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_data() {
        assert!(parse("<html>").is_err());
        assert!(parse(r#"{"date":"2026-12-29","usd":{"eur":0.9}}"#).is_err());
        let many: Vec<_> = (0..30).map(|i| format!(r#""c{i}":{i}"#)).collect();
        let r = parse(&format!(r#"{{"date":"2026-12-29","usd":{{{}}}}}"#, many.join(","))).unwrap();
        assert_eq!(r.usd.len(), 29, "a zero rate is dropped");
        assert!(load_cached(Path::new("/nonexistent")).is_none());
    }
}
