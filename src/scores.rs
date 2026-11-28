//! Local top-10 leaderboard, saved as a small tab-separated text file.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_ENTRIES: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub score: u32,
    pub initials: String,
    /// Level reached (1-based).
    pub level: usize,
    /// "Classic" or "My Levels".
    pub set: String,
    /// YYYY-MM-DD
    pub date: String,
}

pub struct Leaderboard {
    pub entries: Vec<Entry>,
    pub path: PathBuf,
}

/// Where the scores live:
/// - `$RUSTY_RUNNER_SCORES` if set
/// - Linux/BSD: `$XDG_DATA_HOME/rusty-runner/scores.txt` (default `~/.local/share/...`)
/// - macOS: `~/Library/Application Support/RustyRunner/scores.txt`
/// - Windows: `%APPDATA%\RustyRunner\scores.txt`
pub fn default_path() -> PathBuf {
    use std::env::var_os;
    if let Some(p) = var_os("RUSTY_RUNNER_SCORES") {
        return PathBuf::from(p);
    }
    let base: Option<PathBuf> = if cfg!(windows) {
        var_os("APPDATA").map(|p| PathBuf::from(p).join("RustyRunner"))
    } else if cfg!(target_os = "macos") {
        var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/RustyRunner"))
    } else {
        var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|p| p.join("rusty-runner"))
    };
    base.unwrap_or_default().join("scores.txt")
}

/// Keep only letters and digits, uppercase, padded/truncated to 3.
pub fn clean_initials(s: &str) -> String {
    let mut out: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).take(3).collect();
    while out.len() < 3 {
        out.push('A');
    }
    out
}

/// Today's date in the local timezone, as YYYY-MM-DD.
pub fn today() -> String {
    local_date().unwrap_or_else(utc_date)
}

#[cfg(unix)]
fn local_date() -> Option<String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as libc::time_t;
    // SAFETY: localtime_r only writes into the tm we hand it.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return None;
        }
        tm
    };
    Some(format!("{:04}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday))
}

#[cfg(windows)]
fn local_date() -> Option<String> {
    #[repr(C)]
    struct SystemTimeW {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millis: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(st: *mut SystemTimeW);
    }
    let mut st = SystemTimeW { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
    // SAFETY: GetLocalTime fills in the struct and cannot fail.
    unsafe { GetLocalTime(&mut st) };
    Some(format!("{:04}-{:02}-{:02}", st.year, st.month, st.day))
}

#[cfg(not(any(unix, windows)))]
fn local_date() -> Option<String> {
    None
}

fn utc_date() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0) as i64;
    // Civil-from-days (Howard Hinnant's algorithm), UTC.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse(text: &str) -> Vec<Entry> {
    let mut v: Vec<Entry> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some(Entry {
                score: f.first()?.trim().parse().ok()?,
                initials: clean_initials(f.get(1)?),
                level: f.get(2).and_then(|s| s.trim().parse().ok()).unwrap_or(1),
                set: f.get(3).map(|s| s.trim().to_string()).unwrap_or_else(|| "Classic".into()),
                date: f.get(4).map(|s| s.trim().to_string()).unwrap_or_default(),
            })
        })
        .collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.score)); // stable: earlier entries win ties
    v.truncate(MAX_ENTRIES);
    v
}

pub fn serialize(entries: &[Entry]) -> String {
    let mut s = String::from("# Rusty Runner high scores: score, initials, level, set, date (tab separated)\n");
    for e in entries {
        s.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", e.score, e.initials, e.level, e.set, e.date));
    }
    s
}

impl Leaderboard {
    pub fn load() -> Self {
        Self::load_from(default_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let entries = std::fs::read_to_string(&path).map(|t| parse(&t)).unwrap_or_default();
        Leaderboard { entries, path }
    }

    /// Would this score make the top 10?
    pub fn qualifies(&self, score: u32) -> bool {
        score > 0 && (self.entries.len() < MAX_ENTRIES || self.entries.iter().any(|e| score > e.score))
    }

    /// Insert and return the 0-based rank, or None if it didn't place.
    /// A new score ties below existing equal scores.
    pub fn insert(&mut self, e: Entry) -> Option<usize> {
        if !self.qualifies(e.score) {
            return None;
        }
        let rank = self.entries.iter().position(|x| e.score > x.score).unwrap_or(self.entries.len());
        self.entries.insert(rank, e);
        self.entries.truncate(MAX_ENTRIES);
        Some(rank)
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
        }
        std::fs::write(&self.path, serialize(&self.entries)).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    pub fn best(&self) -> Option<&Entry> {
        self.entries.first()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(score: u32, i: &str) -> Entry {
        Entry { score, initials: i.into(), level: 3, set: "Classic".into(), date: "2026-11-27".into() }
    }

    #[test]
    fn ranking_and_truncation() {
        let mut b = Leaderboard { entries: vec![], path: PathBuf::new() };
        assert!(!b.qualifies(0));
        for s in [500, 300, 900, 100] {
            b.insert(e(s, "AAA"));
        }
        let scores: Vec<u32> = b.entries.iter().map(|x| x.score).collect();
        assert_eq!(scores, vec![900, 500, 300, 100]);
        assert_eq!(b.insert(e(500, "TIE")), Some(2)); // ties go below
        for _ in 0..10 {
            b.insert(e(1000, "TOP"));
        }
        assert_eq!(b.entries.len(), MAX_ENTRIES);
        assert!(!b.qualifies(999));
        assert!(b.qualifies(1001));
        assert_eq!(b.insert(e(5, "LOW")), None);
    }

    #[test]
    fn round_trip_and_cleanup() {
        let v = vec![e(2000, "JOE"), e(750, "AB1")];
        assert_eq!(parse(&serialize(&v)), v);
        let junk = "# comment\nnot a score\n300\tx!y\n";
        let p = parse(junk);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].initials, "XYA");
    }

    #[test]
    fn date_format() {
        for d in [today(), utc_date()] {
            assert_eq!(d.len(), 10, "{d}");
            assert!(d.starts_with("20"), "{d}");
        }
    }

    #[test]
    fn save_creates_directory() {
        let dir = std::env::temp_dir().join(format!("rr-test-{}", std::process::id()));
        let path = dir.join("sub").join("scores.txt");
        let mut b = Leaderboard::load_from(path.clone());
        b.insert(e(1234, "ZED"));
        b.save().unwrap();
        assert_eq!(Leaderboard::load_from(path).entries[0].initials, "ZED");
        let _ = std::fs::remove_dir_all(dir);
    }
}
