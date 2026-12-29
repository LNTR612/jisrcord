//! Settings, from the file Jisr writes (`JISR_LOOKS`): `{ "plugins.VolumeBooster.enabled": true, ... }`.
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime};

static FILE: OnceLock<PathBuf> = OnceLock::new();
static NOW: RwLock<Option<Map<String, Value>>> = RwLock::new(None);
static LISTENERS: RwLock<Vec<fn(&str)>> = RwLock::new(Vec::new());

fn read() -> Option<Map<String, Value>> {
    match serde_json::from_slice(&std::fs::read(FILE.get()?).ok()?).ok()? {
        Value::Object(all) => Some(all),
        _ => None,
    }
}

pub fn open() -> bool {
    let Some(file) = std::env::var_os("JISR_LOOKS") else { return false };
    let _ = FILE.set(file.into());
    let all = read();
    let found = all.is_some();
    *NOW.write().unwrap_or_else(|e| e.into_inner()) = all;
    found
}

/// Follows the file, so a setting works without starting Discord again.
pub fn watch() {
    let changed = || FILE.get().and_then(|f| f.metadata().ok()?.modified().ok());
    let mut seen: Option<SystemTime> = changed();
    let _ = std::thread::Builder::new().name("jisr-looks".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let at = changed();
        if at == seen {
            continue;
        }
        let Some(fresh) = read() else { continue };
        seen = at;
        let old = NOW.write().unwrap_or_else(|e| e.into_inner()).replace(fresh.clone()).unwrap_or_default();
        let keys: Vec<&String> = fresh.iter().filter(|(k, v)| old.get(*k) != Some(*v)).map(|(k, _)| k).collect();
        let listeners = LISTENERS.read().unwrap_or_else(|e| e.into_inner()).clone();
        for key in keys {
            for listener in &listeners {
                listener(key);
            }
        }
    });
}

pub fn value(key: &str) -> Option<Value> {
    NOW.read().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(key).cloned()
}

pub fn get_or(key: &str, default: bool) -> bool {
    NOW.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|all| all.get(key)?.as_bool()).unwrap_or(default)
}

pub fn on_change(listener: fn(&str)) {
    LISTENERS.write().unwrap_or_else(|e| e.into_inner()).push(listener);
}
