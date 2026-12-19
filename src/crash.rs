//! If the program ever panics it writes a short report next to the settings and, on Windows,
//! says so in a message box before it exits. (The release build aborts on a panic; this hook
//! runs first.)

use std::path::{Path, PathBuf};

/// `<settings folder>/crash`
pub fn crash_dir() -> Option<PathBuf> {
    crate::util::config_dir().map(|d| d.join("crash"))
}

/// Seconds since 1970 -> (year, month, day, hour, minute, second) in UTC.
fn civil(secs: u64) -> (i64, i64, i64, u64, u64, u64) {
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let s = secs % 86400;
    (y, m, d, s / 3600, (s % 3600) / 60, s % 60)
}

/// `2026-12-19_17-39-05` (UTC), safe to use in a file name.
pub fn stamp(secs: u64) -> String {
    let (y, m, d, h, mi, s) = civil(secs);
    format!("{y:04}-{m:02}-{d:02}_{h:02}-{mi:02}-{s:02}")
}

/// Writes the report and returns where it went. Never overwrites an earlier report.
pub fn write_report(
    dir: &Path,
    secs: u64,
    message: &str,
    location: &str,
    backtrace: &str,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let mut path = dir.join(format!("{}.txt", stamp(secs)));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{}-{n}.txt", stamp(secs)));
        n += 1;
    }
    let (y, m, d, h, mi, s) = civil(secs);
    let text = format!(
        "Zipper-R crash report\nVersion:  {}\nSystem:   {} {}\nTime:     {y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC\n\nMessage:  {message}\nLocation: {location}\n\nBacktrace:\n{backtrace}\n\nPlease attach this file when you report the problem. It contains no archive names or passwords.\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    std::fs::write(&path, text)?;
    Ok(path)
}

#[cfg(windows)]
fn show_message(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (t, c) = (wide(text), wide("Zipper-R"));
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; no parent window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            t.as_ptr(),
            c.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[cfg(not(windows))]
fn show_message(_text: &str) {}

/// Installs the panic hook. Set `ZIPPER_R_NO_DIALOG=1` to skip the message box (for automated tests).
pub fn install() {
    std::panic::set_hook(Box::new(|info| {
        let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "(no message)".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let saved =
            crash_dir().and_then(|d| write_report(&d, secs, &message, &location, &backtrace).ok());
        let shown = match &saved {
            Some(p) => format!(
                "Zipper-R stopped unexpectedly – report saved to {}",
                p.display()
            ),
            None => format!("Zipper-R stopped unexpectedly: {message}"),
        };
        eprintln!("{shown}\n{message} at {location}");
        if std::env::var_os("ZIPPER_R_NO_DIALOG").is_none() {
            show_message(&shown);
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_as_utc_dates() {
        assert_eq!(stamp(0), "1970-01-01_00-00-00");
        assert_eq!(stamp(1_000_000_000), "2001-09-09_01-46-40");
        assert_eq!(stamp(1_782_278_345), "2026-06-24_05-19-05");
        assert_eq!(stamp(951_782_400), "2000-02-29_00-00-00");
    }

    #[test]
    fn a_report_has_the_facts_and_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let a = write_report(
            &dir.path().join("crash"),
            1_000_000_000,
            "boom",
            "src/x.rs:1:2",
            "frame 0\nframe 1",
        )
        .unwrap();
        let b = write_report(
            &dir.path().join("crash"),
            1_000_000_000,
            "again",
            "src/y.rs:3:4",
            "",
        )
        .unwrap();
        assert_ne!(a, b);
        assert!(
            a.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("2001-09-09_01-46-40")
        );
        let text = std::fs::read_to_string(&a).unwrap();
        for want in [
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            "boom",
            "src/x.rs:1:2",
            "frame 1",
            "2001-09-09 01:46:40 UTC",
        ] {
            assert!(text.contains(want), "missing {want}: {text}");
        }
        assert!(std::fs::read_to_string(&b).unwrap().contains("again"));
    }
}
