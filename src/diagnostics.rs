//! Local, bounded diagnostics. Only fixed event codes and numeric counters are persisted.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const MAX_BYTES: u64 = 256 * 1024;
pub struct SessionLock(File);
impl SessionLock {
    pub fn acquire(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join("tui.lock"))?;
        if !file.metadata()?.is_file() || file.metadata()?.nlink() != 1 {
            return Err(io::Error::other("Unsafe session lock file"));
        }
        fs2::FileExt::try_lock_exclusive(&file).map_err(|_| {
            io::Error::other("Another Llamancer TUI is using this configuration directory")
        })?;
        Ok(Self(file))
    }
}
impl Drop for SessionLock {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self.0);
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Event {
    Startup,
    Shutdown,
    ScanStarted,
    ScanCompleted,
    ScanCancelled,
    ScanFailed,
    SettingsSaved,
    InputFailed,
}
impl Event {
    fn name(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Shutdown => "shutdown",
            Self::ScanStarted => "scan_started",
            Self::ScanCompleted => "scan_completed",
            Self::ScanCancelled => "scan_cancelled",
            Self::ScanFailed => "scan_failed",
            Self::SettingsSaved => "settings_saved",
            Self::InputFailed => "input_failed",
        }
    }
}
pub struct Diagnostics {
    path: PathBuf,
}
impl Diagnostics {
    pub fn new(root: &Path) -> Self {
        Self {
            path: root.join("diagnostics.jsonl"),
        }
    }
    pub fn record(&self, event: Event, count: Option<usize>) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.path)?;
        if !file.metadata()?.is_file() || file.metadata()?.nlink() != 1 {
            return Err(io::Error::other("Unsafe diagnostics file"));
        }
        // A single TUI owns this log; reset at the size cap, never retain prompt or path text.
        if file.metadata()?.len() >= MAX_BYTES {
            file.set_len(0)?;
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        writeln!(
            file,
            "{}",
            serde_json::json!({"timestamp":timestamp,"event":event.name(),"count":count})
        )?;
        Ok(())
    }
}
/// Aggregate only allowlisted event codes. Never echo arbitrary log text,
/// unknown event names, timestamps, paths or user-provided fields.
pub fn summary(root: &Path) -> io::Result<String> {
    let path = root.join("diagnostics.jsonl");
    let text = match crate::config::read_state(&path, MAX_BYTES + 1024) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok("No local diagnostic events recorded".into());
        }
        Err(_) => return Err(io::Error::other("Diagnostic history unavailable")),
    };
    let mut counts = [0usize; 8];
    let mut ignored = 0usize;
    let events = [
        Event::Startup,
        Event::Shutdown,
        Event::ScanStarted,
        Event::ScanCompleted,
        Event::ScanCancelled,
        Event::ScanFailed,
        Event::SettingsSaved,
        Event::InputFailed,
    ];
    for line in text.lines() {
        let value = serde_json::from_str::<serde_json::Value>(line).ok();
        let name = value
            .as_ref()
            .and_then(|v| v.get("event"))
            .and_then(|v| v.as_str());
        if let Some(index) = events.iter().position(|event| Some(event.name()) == name) {
            counts[index] += 1;
        } else {
            ignored += 1;
        }
    }
    let mut lines = vec!["Local diagnostic events (retained log only):".to_owned()];
    for (event, count) in events.iter().zip(counts) {
        lines.push(format!("  {}: {count}", event.name()));
    }
    lines.push(format!("  Ignored unknown/malformed entries: {ignored}"));
    if counts[5] > 0 {
        lines.push("  Hint: review model roots and invalid files in Library; retry scan.".into());
    }
    if counts[7] > 0 {
        lines.push("  Hint: repeat the affected action and inspect its on-screen error.".into());
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_lock_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let first = SessionLock::acquire(dir.path()).unwrap();
        assert!(SessionLock::acquire(dir.path()).is_err());
        drop(first);
        assert!(SessionLock::acquire(dir.path()).is_ok());
    }
    #[test]
    fn diagnostic_summary_is_allowlisted_and_read_only() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            summary(dir.path()).unwrap(),
            "No local diagnostic events recorded"
        );
        let log = Diagnostics::new(dir.path());
        log.record(Event::ScanFailed, None).unwrap();
        log.record(Event::InputFailed, None).unwrap();
        let mut file = OpenOptions::new().append(true).open(&log.path).unwrap();
        writeln!(
            file,
            "{}",
            serde_json::json!({"event":"secret-token","path":"/private","count":42})
        )
        .unwrap();
        writeln!(
            file,
            "{}",
            serde_json::json!({"event":"scan_completed","private":"secret-value"})
        )
        .unwrap();
        writeln!(file, "malformed-secret").unwrap();
        let before = fs::read(&log.path).unwrap();
        let report = summary(dir.path()).unwrap();
        assert!(report.contains("scan_failed: 1"));
        assert!(report.contains("scan_completed: 1"));
        assert!(report.contains("Ignored unknown/malformed entries: 2"));
        assert!(report.contains("retry scan"));
        assert!(!report.contains("secret"));
        assert!(!report.contains("/private"));
        assert_eq!(fs::read(&log.path).unwrap(), before);
    }
    #[test]
    fn diagnostics_bounded_and_structured() {
        let dir = tempfile::tempdir().unwrap();
        let log = Diagnostics::new(dir.path());
        fs::write(&log.path, vec![b'x'; MAX_BYTES as usize]).unwrap();
        log.record(Event::ScanCompleted, Some(2)).unwrap();
        let text = fs::read_to_string(&log.path).unwrap();
        let event: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(event["event"], "scan_completed");
        assert_eq!(event["count"], 2);
        assert!(text.len() < 256);
    }
}
