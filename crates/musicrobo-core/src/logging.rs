use crate::profile::default_data_dir;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 1_048_576;
static LOG_LOCK: Mutex<()> = Mutex::new(());
static PANIC_HOOK_ONCE: Once = Once::new();

/// Resolves the rotating log file path (`<data_dir>/logs/musicrobo.log`).
pub fn default_log_path() -> PathBuf {
    default_data_dir().join("logs").join("musicrobo.log")
}

/// Formats a UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) without external date crates.
fn format_utc_timestamp(now: SystemTime) -> String {
    let secs = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let hour = sod / 3_600;
    let min = (sod % 3_600) / 60;
    let sec = sod % 60;

    // Howard Hinnant civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn append_log_to_path(path: &Path, level: &str, target: &str, msg: &str) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }

    if let Ok(meta) = fs::metadata(path)
        && meta.len() >= MAX_LOG_BYTES
    {
        let rotated = path.with_extension("log.1");
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(path, &rotated);
    }

    let ts = format_utc_timestamp(SystemTime::now());
    let clean_msg = msg.replace('\r', " ").replace('\n', " | ");
    let line = format!("{ts} [{level}] [{target}] {clean_msg}\n");

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn append_log(level: &str, target: &str, msg: &str) {
    #[cfg(debug_assertions)]
    {
        eprintln!("[{level}] [{target}] {msg}");
    }
    let path = default_log_path();
    append_log_to_path(&path, level, target, msg);
}

pub fn log_info(target: &str, msg: &str) {
    append_log("INFO", target, msg);
}

pub fn log_warn(target: &str, msg: &str) {
    append_log("WARN", target, msg);
}

pub fn log_error(target: &str, msg: &str) {
    append_log("ERROR", target, msg);
}

/// Installs a panic hook once per process that records panic messages and locations to disk.
pub fn install_panic_hook(component: &'static str) {
    PANIC_HOOK_ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            let msg = format!("PANIC in {component} at {location}: {payload}");
            append_log_to_path(&default_log_path(), "PANIC", component, &msg);
            prev(info);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_rotates_log_file() {
        let dir = std::env::temp_dir().join(format!("musicrobo-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log_path = dir.join("musicrobo.log");

        append_log_to_path(&log_path, "INFO", "test", "hello world");
        let content = fs::read_to_string(&log_path).unwrap();
        assert!(content.contains("[INFO] [test] hello world"));
        assert!(content.contains('Z'));

        // Exceed rotation threshold and confirm rotation creates `.log.1`.
        let big = "x".repeat((MAX_LOG_BYTES as usize) + 64);
        append_log_to_path(&log_path, "WARN", "test", &big);
        append_log_to_path(&log_path, "ERROR", "test", "after rotate");

        let rotated = log_path.with_extension("log.1");
        assert!(rotated.exists(), "expected rotated log file");
        let after = fs::read_to_string(&log_path).unwrap();
        assert!(after.contains("[ERROR] [test] after rotate"));

        let _ = fs::remove_dir_all(&dir);
    }
}
