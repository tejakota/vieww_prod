//! Loading time zones: the operating system's zone database, else
//! Wright's own table.
//!
//! The parsing is pure and lives in `wright_core::schedule`; this module
//! only finds and reads the file. Search order: `$TZDIR`, then the
//! standard locations on Linux and macOS, then the rules built into Wright
//! ([`crate::tz_rules`], every IANA zone's current rule) for machines that
//! ship no database: Windows, and minimal containers. A schedule fires in
//! the future, so the current rule is what it needs; the system's files,
//! where there are any, win because its updates keep them current. A zone
//! name is validated before it touches the filesystem (no `..`, no
//! absolute paths).

use std::path::PathBuf;

use wright_core::schedule::TimeZone;

const DIRS: &[&str] = &[
    "/usr/share/zoneinfo",
    "/usr/lib/zoneinfo",
    "/usr/share/lib/zoneinfo",
    "/etc/zoneinfo",
];

/// Where zones come from on this machine, for `wright doctor`.
pub fn source() -> String {
    match zone_dirs()
        .into_iter()
        .find(|d| d.join("Asia/Kolkata").is_file())
    {
        Some(d) => format!("system zone database ({})", d.display()),
        None => format!(
            "Wright's own rules (tzdata {}): this machine has no zone database",
            crate::tz_rules::TZDATA_VERSION
        ),
    }
}

fn zone_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(d) = std::env::var("TZDIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.extend(DIRS.iter().map(PathBuf::from));
    dirs
}

/// Load a zone by IANA name ("Asia/Kolkata"). "UTC" needs no file.
pub fn load(name: &str) -> Result<TimeZone, String> {
    load_in(name, &zone_dirs())
}

/// [`load`], looking in `dirs` before Wright's own rules.
pub fn load_in(name: &str, dirs: &[PathBuf]) -> Result<TimeZone, String> {
    if matches!(name, "UTC" | "Etc/UTC" | "Z" | "GMT" | "Etc/GMT") {
        return Ok(TimeZone::utc());
    }
    let valid = !name.is_empty()
        && !name.starts_with('/')
        && !name.split('/').any(|p| p == ".." || p.is_empty())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c));
    if !valid {
        return Err(format!(
            "'{name}' is not a valid time zone name (like Asia/Kolkata)"
        ));
    }
    for d in dirs {
        let p = d.join(name);
        if let Ok(bytes) = std::fs::read(&p) {
            return TimeZone::from_tzif(name, &bytes);
        }
    }
    builtin(name).unwrap_or_else(|| {
        Err(format!(
            "'{name}' is not a time zone Wright knows (tzdata {}): use a name like Asia/Kolkata, or tz=\"UTC\"",
            crate::tz_rules::TZDATA_VERSION
        ))
    })
}

/// A zone from Wright's own table, for a machine with no zone database.
pub fn builtin(name: &str) -> Option<Result<TimeZone, String>> {
    let files = crate::tz_rules::FILES;
    if let Ok(at) = files.binary_search_by(|(n, _)| (*n).cmp(name)) {
        return Some(TimeZone::from_tzif(name, files[at].1));
    }
    let rules = crate::tz_rules::RULES;
    let at = rules.binary_search_by(|(n, _)| (*n).cmp(name)).ok()?;
    Some(TimeZone::from_posix(name, rules[at].1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wright_core::schedule::{days_from_civil, Cron};

    fn utc(y: i64, m: u32, d: u32, h: i64, mi: i64) -> i64 {
        days_from_civil(y, m, d) * 86400 + h * 3600 + mi * 60
    }

    #[test]
    fn real_zone_files_agree_with_the_rules() {
        let Ok(kolkata) = load("Asia/Kolkata") else {
            eprintln!("no zone database on this machine; skipping");
            return;
        };
        assert_eq!(kolkata.offset_at(utc(2026, 10, 20, 0, 0)), 5 * 3600 + 1800);
        let ny = load("America/New_York").unwrap();
        assert_eq!(ny.offset_at(utc(2026, 7, 1, 12, 0)), -4 * 3600);
        assert_eq!(ny.offset_at(utc(2026, 12, 1, 12, 0)), -5 * 3600);
        // Historic: 1990 had DST too (from the transition table, not the footer).
        assert_eq!(ny.offset_at(utc(1990, 7, 1, 12, 0)), -4 * 3600);
        let next = Cron::parse("0 8 * * *")
            .unwrap()
            .next_after(utc(2026, 10, 20, 10, 0), &kolkata)
            .unwrap();
        assert_eq!(next, utc(2026, 10, 21, 2, 30));
    }

    #[test]
    fn a_machine_with_no_zone_database_still_schedules() {
        // Windows, or a container without tzdata: no directories at all.
        let kolkata = load_in("Asia/Kolkata", &[]).unwrap();
        assert_eq!(kolkata.offset_at(utc(2026, 12, 24, 0, 0)), 5 * 3600 + 1800);
        assert!(load_in("America/Havana", &[]).is_ok(), "a zone kept whole");
        let e = load_in("Mars/Olympus_Mons", &[]).unwrap_err();
        assert!(
            e.contains("not a time zone Wright knows") && e.contains("tzdata"),
            "{e}"
        );
        assert!(load_in("../../etc/passwd", &[])
            .unwrap_err()
            .contains("not a valid"));
    }

    #[test]
    fn hostile_names_never_touch_the_filesystem() {
        for bad in ["../../etc/passwd", "/etc/passwd", "Asia//Kolkata", "a b"] {
            assert!(load(bad).unwrap_err().contains("not a valid"), "{bad}");
        }
        assert_eq!(load("UTC").unwrap().offset_at(0), 0);
    }

    #[test]
    fn the_builtin_table_is_sorted_and_every_rule_parses() {
        let rules = crate::tz_rules::RULES;
        assert!(rules.len() > 500);
        assert!(
            rules.windows(2).all(|w| w[0].0 < w[1].0),
            "sorted, no duplicates"
        );
        let files = crate::tz_rules::FILES;
        assert!(files.windows(2).all(|w| w[0].0 < w[1].0));
        for (name, bytes) in files {
            assert!(TimeZone::from_tzif(name, bytes).is_ok(), "{name}");
        }
        for (name, rule) in rules {
            assert!(TimeZone::from_posix(name, rule).is_ok(), "{name}: {rule}");
        }
    }

    #[test]
    fn without_a_zone_database_the_builtin_rules_schedule_correctly() {
        let kolkata = builtin("Asia/Kolkata").unwrap().unwrap();
        assert_eq!(kolkata.offset_at(utc(2026, 10, 20, 0, 0)), 5 * 3600 + 1800);
        let next = Cron::parse("0 8 * * *")
            .unwrap()
            .next_after(utc(2026, 10, 20, 10, 0), &kolkata)
            .unwrap();
        assert_eq!(next, utc(2026, 10, 21, 2, 30));
        let ny = builtin("America/New_York").unwrap().unwrap();
        assert_eq!(ny.offset_at(utc(2027, 7, 1, 12, 0)), -4 * 3600);
        assert_eq!(ny.offset_at(utc(2027, 12, 1, 12, 0)), -5 * 3600);
        assert!(builtin("Asia/Calcutta").is_some(), "old names too");
        assert!(builtin("Mars/Olympus_Mons").is_none());
    }

    /// Where the system has a database, the built-in rule must give the
    /// same offset for the next three years (every zone, every 6 hours).
    #[test]
    fn the_builtin_rules_agree_with_the_system_database_from_now_on() {
        if std::fs::metadata("/usr/share/zoneinfo/Asia/Kolkata").is_err() {
            eprintln!("no zone database on this machine; skipping");
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let mut differ = Vec::new();
        for (name, _) in crate::tz_rules::RULES {
            let Ok(bytes) = std::fs::read(std::path::Path::new("/usr/share/zoneinfo").join(name))
            else {
                continue;
            };
            let system = TimeZone::from_tzif(name, &bytes).unwrap();
            let ours = builtin(name).unwrap().unwrap();
            if let Some(t) = (0..(3 * 365 * 4))
                .map(|i| now + i * 6 * 3600)
                .find(|t| system.offset_at(*t) != ours.offset_at(*t))
            {
                differ.push(format!("{name} at {t}"));
            }
        }
        assert!(differ.is_empty(), "built-in rules differ: {differ:?}");
    }
}
