//! Remember the window's size so a resize sticks across launches.
//!
//! The size is stored in logical points, so a window resized on a display with one
//! scale factor comes back the same size after being dragged to a display with another.
//! Only the size is remembered: the window is still centered when it opens.

use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

/// Smallest size the window may be restored to. Kept in step with the min sizes in
/// tauri.conf.json so a stored size can never open smaller than the window allows.
pub const MIN_WIDTH: f64 = 1200.0;
pub const MIN_HEIGHT: f64 = 420.0;

/// How long the resize has to be still before it is written. A drag fires many resize
/// events; this waits for the last of them instead of writing on each one.
const SETTLE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// Where the remembered size lives, beside the other Port Map state files.
pub fn state_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/Port Map/window.json")
}

/// A size that could really have come from a window on a screen. Anything else in the
/// file is ignored rather than used to open a window of some impossible size.
fn plausible(s: Size) -> Option<Size> {
    if !s.width.is_finite() || !s.height.is_finite() {
        return None;
    }
    if s.width < MIN_WIDTH || s.height < MIN_HEIGHT {
        return None;
    }
    // A window split across a wall of displays is still nowhere near this wide.
    if s.width > 20_000.0 || s.height > 20_000.0 {
        return None;
    }
    Some(s)
}

fn load_from(p: &PathBuf) -> Option<Size> {
    let text = std::fs::read_to_string(p).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let s = Size {
        width: v.get("width")?.as_f64()?,
        height: v.get("height")?.as_f64()?,
    };
    plausible(s)
}

fn save_to(p: &PathBuf, s: Size) {
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let body = json!({ "width": s.width, "height": s.height });
    let _ = std::fs::write(p, body.to_string());
}

/// The last size this Mac opened the window at, if one was ever stored.
pub fn load() -> Option<Size> {
    load_from(&state_file())
}

/// Store the size the window was left at.
pub fn save(s: Size) {
    let Some(s) = plausible(s) else { return };
    save_to(&state_file(), s);
}

/// Where the resize talks to the background writer. A drag puts many sizes into the
/// channel; the writer holds the latest and writes it once the resize goes quiet.
fn sizes() -> &'static mpsc::Sender<Size> {
    static TX: OnceLock<mpsc::Sender<Size>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Size>();
        thread::spawn(move || {
            let mut latest: Option<Size> = None;
            loop {
                match rx.recv_timeout(SETTLE) {
                    Ok(size) => latest = Some(size),
                    Err(RecvTimeoutError::Timeout) => {
                        if let Some(size) = latest.take() {
                            save(size);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        if let Some(size) = latest.take() {
                            save(size);
                        }
                        break;
                    }
                }
            }
        });
        tx
    })
}

/// Note that the window is now this size. Written once the resize stops moving, and
/// only if the size is one a window could actually have.
pub fn remember(width: f64, height: f64) {
    let size = Size { width, height };
    if plausible(size).is_none() {
        return;
    }
    let _ = sizes().send(size);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("pm-window-{}-{name}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn a_stored_size_is_read_back() {
        let p = tmp("roundtrip");
        save_to(&p, Size { width: 1400.0, height: 900.0 });
        assert_eq!(load_from(&p), Some(Size { width: 1400.0, height: 900.0 }));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn a_missing_or_unusable_file_opens_at_the_default_size() {
        let p = tmp("missing");
        assert_eq!(load_from(&p), None);

        // Smaller than the window allows, and not a number a window could have.
        for bad in [
            r#"{"width":400,"height":300}"#,
            r#"{"width":1201,"height":419}"#,
            r#"{"width":99999,"height":900}"#,
            r#"{"width":null,"height":900}"#,
            r#"{}"#,
            r#"not json"#,
        ] {
            std::fs::write(&p, bad).unwrap();
            assert_eq!(load_from(&p), None, "should be ignored: {bad}");
        }
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn an_unusable_size_is_not_written_over_a_good_one() {
        let p = tmp("keep");
        save_to(&p, Size { width: 1400.0, height: 900.0 });
        assert!(plausible(Size { width: 100.0, height: 100.0 }).is_none());
        assert_eq!(load_from(&p), Some(Size { width: 1400.0, height: 900.0 }));
        let _ = std::fs::remove_file(&p);
    }
}
