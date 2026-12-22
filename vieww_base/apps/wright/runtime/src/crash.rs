//! When Wright crashes, it leaves a note.
//!
//! A panic anywhere in the process (the window, a worker thread, the CLI)
//! writes a plain-text report under `<wright home>/crashes/`, next to the
//! rest of what Wright keeps about you, and nowhere else: nothing is sent.
//! On Windows the window has no console, so without this a crash
//! disappears with no trace at all.
//!
//! The next time the window opens it says so once, with a way to open the
//! folder; `wright doctor --report` puts the latest reports in the bundle
//! a person can choose to send with a bug report.
//!
//! The default panic message still goes to stderr as before: the hook is
//! added in front of it, not instead of it.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

/// How many reports are kept; older ones are removed as new ones arrive.
pub const KEEP: usize = 20;

/// The name of the marker that says which report was last shown.
const SEEN: &str = "seen";

/// Where crash reports are kept.
pub fn dir() -> PathBuf {
    crate::config::wright_home().join("crashes")
}

/// Install the hook. Safe to call more than once; only the first counts.
/// `version` is the app's version, written at the top of every report.
pub fn install(version: &'static str) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // A report that cannot be written must not turn one panic
            // into two: every step here ignores its own failure.
            let _ = write_report(&dir(), version, info);
            before(info);
        }));
    });
}

fn write_report(
    dir: &Path,
    version: &str,
    info: &std::panic::PanicHookInfo<'_>,
) -> std::io::Result<PathBuf> {
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(a panic with no message)".into());
    let place = info
        .location()
        .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
        .unwrap_or_else(|| "(unknown)".into());
    let thread = std::thread::current()
        .name()
        .unwrap_or("(unnamed)")
        .to_string();
    let trace = std::backtrace::Backtrace::force_capture();
    let text = report_text(version, &thread, &place, &message, &trace.to_string());
    save(dir, &text)
}

/// The report's words. Separate from the hook so it can be tested.
pub fn report_text(version: &str, thread: &str, place: &str, message: &str, trace: &str) -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "Wright crash report\n\
         version   {version}\n\
         system    {} {}\n\
         when      {secs} (seconds since 1970, UTC)\n\
         thread    {thread}\n\
         where     {place}\n\
         \n\
         {}\n\
         \n\
         backtrace\n\
         {trace}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        crate::secrets::redact_text(message),
    )
}

/// Write `text` as a new report in `dir`, and trim the folder to [`KEEP`].
pub fn save(dir: &Path, text: &str) -> std::io::Result<PathBuf> {
    crate::config::create_private_dir(dir).map_err(std::io::Error::other)?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut path = dir.join(format!("crash-{millis}.txt"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("crash-{millis}-{n}.txt"));
        n += 1;
    }
    let mut f = fs::File::create(&path)?;
    f.write_all(text.as_bytes())?;
    f.flush()?;
    trim(dir);
    Ok(path)
}

/// The reports in `dir`, newest first.
pub fn reports(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".txt"))
        })
        .map(|p| {
            let at = fs::metadata(&p)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            (at, p)
        })
        .collect();
    // Newest first; the name (which carries the time) breaks a tie.
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    found.into_iter().map(|(_, p)| p).collect()
}

fn trim(dir: &Path) {
    for old in reports(dir).into_iter().skip(KEEP) {
        let _ = fs::remove_file(old);
    }
}

/// The newest report not yet shown to the person, if any.
pub fn unseen(dir: &Path) -> Option<PathBuf> {
    let newest = reports(dir).into_iter().next()?;
    let seen = fs::read_to_string(dir.join(SEEN)).unwrap_or_default();
    let name = newest.file_name()?.to_string_lossy().to_string();
    (seen.trim() != name).then_some(newest)
}

/// Remember that the newest report has been shown.
pub fn mark_seen(dir: &Path) {
    if let Some(newest) = reports(dir).into_iter().next() {
        if let Some(name) = newest.file_name() {
            let _ = fs::write(dir.join(SEEN), name.to_string_lossy().as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wright-crash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_report_says_what_where_and_on_what() {
        let text = report_text("1.2.3", "main", "app/src/x.rs:1:2", "boom", "0: frame");
        for part in [
            "version   1.2.3",
            "thread    main",
            "app/src/x.rs:1:2",
            "boom",
            "0: frame",
        ] {
            assert!(text.contains(part), "{part:?} in {text}");
        }
        assert!(text.contains(std::env::consts::OS));
    }

    #[test]
    fn a_report_does_not_carry_a_key_that_was_in_the_message() {
        let text = report_text(
            "1",
            "main",
            "x",
            "request failed: Authorization: Bearer sk-abcdefghijklmnopqrstuvwxyz123456",
            "",
        );
        assert!(!text.contains("abcdefghijklmnopqrstuvwxyz123456"), "{text}");
    }

    #[test]
    fn reports_are_listed_newest_first_kept_to_a_limit_and_shown_once() {
        let dir = temp("list");
        for i in 0..(KEEP + 3) {
            save(&dir, &format!("report {i}")).unwrap();
            // Distinct modification times on coarse file systems.
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let all = reports(&dir);
        assert_eq!(all.len(), KEEP, "trimmed to the limit");
        let newest = fs::read_to_string(&all[0]).unwrap();
        assert_eq!(newest, format!("report {}", KEEP + 2));

        assert_eq!(unseen(&dir), Some(all[0].clone()), "a new crash is unseen");
        mark_seen(&dir);
        assert_eq!(unseen(&dir), None, "shown once");
        std::thread::sleep(std::time::Duration::from_millis(5));
        let next = save(&dir, "again").unwrap();
        assert_eq!(unseen(&dir), Some(next), "a later crash is new again");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_folder_means_no_reports() {
        let dir = temp("none");
        assert!(reports(&dir).is_empty());
        assert_eq!(unseen(&dir), None);
        mark_seen(&dir); // does not create anything or fail
        assert!(!dir.exists());
    }

    #[test]
    fn a_panic_on_a_thread_writes_a_report() {
        // The hook reads WRIGHT_HOME through `dir()`; drive the writer
        // directly with a real panic's info instead of touching the
        // process-wide hook from a test.
        let dir = temp("hook");
        let d2 = dir.clone();
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = write_report(&d2, "9.9.9", info);
        }));
        let r = std::thread::Builder::new()
            .name("worker".into())
            .spawn(|| panic!("the worker gave up"))
            .unwrap()
            .join();
        std::panic::set_hook(prev);
        assert!(r.is_err());
        // Another test's panic may land here too while the hook is swapped:
        // find this one by its words.
        let text = reports(&dir)
            .iter()
            .filter_map(|p| fs::read_to_string(p).ok())
            .find(|t| t.contains("the worker gave up"))
            .expect("the panic left a report");
        assert!(
            text.contains("the worker gave up") && text.contains("thread    worker"),
            "{text}"
        );
        assert!(
            text.contains("crash.rs"),
            "the place is in the report: {text}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
