// Agent-authored findings about a device. Port Map's hardware read is strictly
// read-only; these notes are a separate, local store an LLM can write back to, to add
// colour the hardware itself does not report (what a device is for, its release year,
// a correction to a guessed name). Nothing here touches hardware, volumes or settings.
//
// A write never discards an earlier one. The latest write of a field is that field's
// current value; the whole list, each entry stamped with when and who wrote it, is the
// history. So an override is visible as an override, with every prior claim kept.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Entry {
    /// What this note is about, e.g. "note", "release_year", "purpose", "name".
    pub field: String,
    pub value: String,
    /// Who wrote it: a name the caller passes, else "agent".
    pub source: String,
    /// Milliseconds since the Unix epoch, when it was recorded.
    pub at_ms: i64,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct DeviceFindings {
    /// Every write, oldest first. Append-only.
    pub history: Vec<Entry>,
}

impl DeviceFindings {
    /// The current value of each field: its most recent write.
    pub fn current(&self) -> BTreeMap<String, Entry> {
        let mut cur: BTreeMap<String, Entry> = BTreeMap::new();
        for e in &self.history {
            cur.insert(e.field.clone(), e.clone());
        }
        cur
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Findings {
    pub by_key: BTreeMap<String, DeviceFindings>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home).join("Library/Application Support/Port Map/findings.json")
}

impl Findings {
    pub fn load(p: &std::path::Path) -> Findings {
        std::fs::read(p)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, p: &std::path::Path) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, p);
            }
        }
    }

    pub fn record(&mut self, key: &str, field: &str, value: &str, source: &str) -> Entry {
        let field = if field.trim().is_empty() { "note" } else { field.trim() };
        let source = if source.trim().is_empty() { "agent" } else { source.trim() };
        let e = Entry {
            field: field.to_string(),
            value: value.to_string(),
            source: source.to_string(),
            at_ms: now_ms(),
        };
        self.by_key.entry(key.to_string()).or_default().history.push(e.clone());
        e
    }

    /// Drops every finding for a key. Returns whether anything was there.
    pub fn clear(&mut self, key: &str) -> bool {
        self.by_key.remove(key).is_some()
    }

    pub fn get(&self, key: &str) -> Option<&DeviceFindings> {
        self.by_key.get(key)
    }
}

/// A device's findings as JSON for a tool result or the drawer: the current value of
/// each field (with who wrote it and when) and the full ordered history. A device with
/// nothing recorded gets empty current/history, never null, so callers need no guard.
pub fn view(df: Option<&DeviceFindings>) -> Value {
    let empty = DeviceFindings::default();
    let df = df.unwrap_or(&empty);
    let current: Vec<Value> = df
        .current()
        .into_iter()
        .map(|(_, e)| json!({ "field": e.field, "value": e.value, "source": e.source, "at_ms": e.at_ms }))
        .collect();
    let history: Vec<Value> = df
        .history
        .iter()
        .map(|e| json!({ "field": e.field, "value": e.value, "source": e.source, "at_ms": e.at_ms }))
        .collect();
    json!({ "current": current, "history": history })
}

/// The stable device key for findings, in the same shape `scan::device_key` produces,
/// so a note written by key lines up with a device read from a live scan. A USB device
/// is keyed by its id and serial; an Apple device with no USB serial falls back to its
/// ECID. Returns None when nothing stable identifies the device.
pub fn key_from_parts(usb_id: Option<&str>, serial: Option<&str>, ecid: Option<&str>) -> Option<String> {
    let usb_id = usb_id.map(str::trim).filter(|s| !s.is_empty());
    if let Some(id) = usb_id {
        return Some(format!("usb:{}:{}", id.to_lowercase(), serial.unwrap_or("").trim()));
    }
    ecid.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|e| format!("ecid:{}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_write_of_a_field_is_current_and_history_keeps_the_old_one() {
        let mut f = Findings::default();
        f.record("usb:05ac:1114:A", "release_year", "2022", "opus-a");
        f.record("usb:05ac:1114:A", "release_year", "2021", "opus-b");
        let df = f.get("usb:05ac:1114:A").unwrap();
        let cur = df.current();
        assert_eq!(cur.get("release_year").unwrap().value, "2021");
        assert_eq!(cur.get("release_year").unwrap().source, "opus-b");
        assert_eq!(df.history.len(), 2, "both writes are kept");
    }

    #[test]
    fn distinct_fields_coexist_in_current() {
        let mut f = Findings::default();
        f.record("k", "note", "desk display", "you");
        f.record("k", "purpose", "monitor", "you");
        assert_eq!(f.get("k").unwrap().current().len(), 2);
    }

    #[test]
    fn empty_field_and_source_fall_back() {
        let mut f = Findings::default();
        let e = f.record("k", "  ", "x", "");
        assert_eq!(e.field, "note");
        assert_eq!(e.source, "agent");
    }

    #[test]
    fn clear_drops_everything_for_a_key() {
        let mut f = Findings::default();
        f.record("k", "note", "x", "you");
        assert!(f.clear("k"));
        assert!(!f.clear("k"));
        assert!(f.get("k").is_none());
    }

    #[test]
    fn a_usb_device_keys_by_id_and_serial_an_apple_one_falls_back_to_ecid() {
        assert_eq!(
            key_from_parts(Some("05AC:1114"), Some("ABC"), None).unwrap(),
            "usb:05ac:1114:ABC"
        );
        assert_eq!(key_from_parts(None, None, Some("001A")).unwrap(), "ecid:001A");
        assert!(key_from_parts(None, None, None).is_none());
    }
}
