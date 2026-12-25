//! `--demo` (together with `--screenshot`): the picture shows made-up names only, so the
//! documentation screenshots never contain file names from the computer they were taken on.
//!
//!   --demo           an open archive with sample files and a neutral Recent list
//!   --demo=empty     the empty start screen with the same Recent list
//!   --demo=extract   the open archive with the Extract window on top
//!
//! Add `--dark` for the dark theme. `scripts/make-screenshots.ps1` takes all four pictures.

use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Open,
    Empty,
    Extract,
}

pub fn parse(args: &[String]) -> Option<Mode> {
    args.iter().find_map(|a| match a.as_str() {
        "--demo" => Some(Mode::Open),
        "--demo=empty" => Some(Mode::Empty),
        "--demo=extract" => Some(Mode::Extract),
        _ => None,
    })
}

/// The four names shown under "Recent archives" (the files do not exist).
pub fn recent_names() -> Vec<PathBuf> {
    [
        "Project-files.zip",
        "Photos-2026.7z",
        "Backup.tar.gz",
        "Manual.pdf.zip",
    ]
    .iter()
    .map(|n| PathBuf::from("Documents").join(n))
    .collect()
}

/// What the Extract window shows as the destination in the demo picture.
pub const DESTINATION: &str = "Documents/Extracted";

/// Sample content: `(path inside the archive, size in bytes, kind)`; kind `t` = text-like, `b` = already compressed.
const FILES: &[(&str, usize, char)] = &[
    ("Project-files/Report-2026.docx", 2_400_000, 'b'),
    ("Project-files/Budget.xlsx", 640_000, 'b'),
    ("Project-files/Meeting-notes.txt", 18_000, 't'),
    ("Project-files/Presentation.pptx", 6_800_000, 'b'),
    ("Project-files/Manual.pdf", 4_300_000, 'b'),
    ("Project-files/Customers.csv", 12_600_000, 't'),
    ("Project-files/Logo.png", 1_100_000, 'b'),
    ("Project-files/README.md", 2_400, 't'),
];

fn text_like(n: usize, seed: usize) -> Vec<u8> {
    let words = [
        "project", "report", "budget", "meeting", "schedule", "customer", "invoice", "summary",
        "review", "plan",
    ];
    let mut out = Vec::with_capacity(n + 16);
    let mut i = seed;
    while out.len() < n {
        out.extend_from_slice(words[i % words.len()].as_bytes());
        out.push(if i.is_multiple_of(7) { b'\n' } else { b' ' });
        i = i.wrapping_mul(31).wrapping_add(7);
    }
    out.truncate(n);
    out
}

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

/// Writes the sample archive (made-up files, fixed dates) to `path`.
pub fn write_sample(path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut w = zip::ZipWriter::new(std::fs::File::create(path)?);
    let when = zip::DateTime::from_date_and_time(2026, 7, 14, 9, 30, 0).unwrap_or_default();
    for (i, (name, size, kind)) in FILES.iter().enumerate() {
        let data = if *kind == 't' {
            text_like(*size, i + 3)
        } else {
            noise(*size, 0x9E37_79B9 + i as u64)
        };
        let opts = zip::write::SimpleFileOptions::default()
            .last_modified_time(when)
            .compression_method(zip::CompressionMethod::Deflated);
        w.start_file(*name, opts).map_err(std::io::Error::other)?;
        w.write_all(&data)?;
    }
    w.finish().map_err(std::io::Error::other)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn demo_modes_are_understood() {
        assert_eq!(
            parse(&args(&["zipper-r", "--screenshot", "a.png", "--demo"])),
            Some(Mode::Open)
        );
        assert_eq!(parse(&args(&["x", "--demo=empty"])), Some(Mode::Empty));
        assert_eq!(
            parse(&args(&["x", "--demo=extract", "--dark"])),
            Some(Mode::Extract)
        );
        assert_eq!(parse(&args(&["x", "--screenshot", "a.png"])), None);
        assert_eq!(
            parse(&args(&["x", "--demo-extract", "d"])),
            None,
            "the older --demo-extract option is separate"
        );
    }

    #[test]
    fn the_demo_uses_only_made_up_names() {
        let recent: Vec<String> = recent_names()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            recent,
            [
                "Project-files.zip",
                "Photos-2026.7z",
                "Backup.tar.gz",
                "Manual.pdf.zip"
            ]
        );
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sample.zip");
        write_sample(&p).unwrap();
        let entries = crate::archive::list(&p, "").unwrap();
        assert_eq!(entries.iter().filter(|e| !e.is_dir).count(), FILES.len());
        assert!(entries.iter().all(|e| e.path.starts_with("Project-files/")));
        // Nothing from this computer's user name or folders can end up in the picture.
        let me = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default();
        let shown = format!(
            "{recent:?}{:?}{DESTINATION}",
            entries.iter().map(|e| &e.path).collect::<Vec<_>>()
        );
        assert!(me.len() < 3 || !shown.to_lowercase().contains(&me.to_lowercase()));
        // Varied compression ratios and one fixed date make a believable picture.
        let ratios: Vec<u64> = entries
            .iter()
            .filter(|e| e.size > 0)
            .map(|e| 100 * e.packed.unwrap_or(0) / e.size)
            .collect();
        assert!(
            ratios.iter().any(|r| *r < 40) && ratios.iter().any(|r| *r > 90),
            "{ratios:?}"
        );
        assert!(
            entries
                .iter()
                .all(|e| e.modified.starts_with("14 Jul 2026")),
            "{:?}",
            entries.iter().map(|e| &e.modified).collect::<Vec<_>>()
        );
    }
}
