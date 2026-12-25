//! Small helpers: opening files and folders, sizes, names, the settings folder.

use crate::*;

pub(crate) fn launch_default(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        launch_windows_with(path, |file| {
            // Pass the document directly to its file association, not Explorer's folder parser.
            unsafe {
                windows_sys::Win32::UI::Shell::ShellExecuteW(
                    std::ptr::null_mut(),
                    windows_sys::w!("open"),
                    file.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                ) as isize
            }
        })
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        let mut c = std::process::Command::new("open");
        #[cfg(not(target_os = "macos"))]
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
pub(crate) fn launch_windows_with(
    path: &Path,
    open: impl FnOnce(&[u16]) -> isize,
) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    if !path
        .metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .is_file()
    {
        return Err("The extracted item is not a file".into());
    }
    let mut file: Vec<u16> = path.as_os_str().encode_wide().collect();
    if file.contains(&0) {
        return Err("The file name contains an invalid null character".into());
    }
    file.push(0);
    let result = open(&file);
    if result > 32 {
        Ok(())
    } else if result == 31 || result == 27 {
        Err("Windows has no usable default app for this file type. Choose one in Settings > Apps > Default apps".into())
    } else {
        Err(format!(
            "Windows could not open {} (shell error {result})",
            path.display()
        ))
    }
}

#[cfg(all(test, windows))]
mod file_open_tests {
    use super::*;

    #[test]
    fn windows_opener_passes_the_exact_file_path_without_command_line_quoting() {
        let path = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!(
                "readme \u{00e9} & sample-{}.txt",
                std::process::id()
            ));
        std::fs::write(&path, "readme").unwrap();
        let result = launch_windows_with(&path, |wide| {
            let decoded = String::from_utf16(&wide[..wide.len() - 1]).unwrap();
            assert_eq!(Path::new(&decoded), path);
            assert_eq!(wide.last(), Some(&0));
            33
        });
        std::fs::remove_file(path).unwrap();
        result.unwrap();
    }

    #[test]
    fn windows_opener_reports_association_failures_instead_of_claiming_success() {
        let path = std::env::current_exe().unwrap();
        let error = launch_windows_with(&path, |_| 31).unwrap_err();
        assert!(error.contains("default app"));
        assert!(
            launch_windows_with(&path, |_| 5)
                .unwrap_err()
                .contains("shell error 5")
        );
    }

    #[test]
    fn windows_opener_never_dispatches_a_folder_or_missing_file() {
        let dir = std::env::current_dir().unwrap();
        assert!(launch_windows_with(&dir, |_| panic!("a folder must not be opened")).is_err());
        let missing = dir
            .join("target")
            .join(format!("missing-open-test-{}.mp4", std::process::id()));
        assert!(
            launch_windows_with(&missing, |_| panic!("a missing file must not be opened")).is_err()
        );
    }
}

pub(crate) fn fmt_dur(secs: f32) -> String {
    let s = secs as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// File types that run code or change the system when opened. They are never launched from inside an archive.
pub(crate) const RISKY_EXTENSIONS: &[&str] = &[
    "exe",
    "msi",
    "bat",
    "cmd",
    "com",
    "scr",
    "ps1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "hta",
    "jar",
    "lnk",
    "reg",
    "dll",
    "sh",
    "app",
    "pif",
    "cpl",
    "msc",
    "appx",
    "msix",
    "url",
    "chm",
    "wsh",
    "ws",
    "psm1",
    "psd1",
    "ps1xml",
    "msp",
    "msh",
    "inf",
    "scf",
    "application",
    "gadget",
    "xbap",
    "library-ms",
    "settingcontent-ms",
    "appref-ms",
];

/// Office files that may carry macros: they open, but only after the person has been warned.
pub(crate) const MACRO_EXTENSIONS: &[&str] = &[
    "docm", "dotm", "xlsm", "xltm", "xlam", "pptm", "potm", "ppam",
];

pub(crate) fn is_risky(ext: &str) -> bool {
    RISKY_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

pub(crate) fn can_contain_macros(ext: &str) -> bool {
    MACRO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

pub(crate) fn is_archive_name(n: &str) -> bool {
    let n = n.to_lowercase();
    [
        ".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst",
        ".lz4", ".cab", ".iso", ".jar", ".cbz", ".cbr", ".epub", ".apk", ".whl", ".wim", ".arj",
        ".lzh", ".lha", ".sit", ".cpio", ".rpm", ".deb", ".udeb", ".a", ".ar",
    ]
    .iter()
    .any(|e| n.ends_with(e))
}

pub(crate) fn human(n: u64) -> String {
    let mut f = n as f64;
    for u in ["B", "KB", "MB", "GB"] {
        if f < 1024.0 {
            return if u == "B" {
                format!("{n} B")
            } else if f >= 10.0 {
                format!("{:.0} {u}", f)
            } else {
                format!("{:.1} {u}", f)
            };
        }
        f /= 1024.0;
    }
    format!("{:.1} TB", f)
}

pub(crate) fn type_of(name: &str, is_dir: bool) -> String {
    if is_dir {
        return "Folder".into();
    }
    let ext = name
        .rsplit_once('.')
        .map(|x| x.1.to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xls" => "Excel".into(),
        "docx" | "doc" => "Word".into(),
        "pptx" | "ppt" => "PowerPoint".into(),
        "pdf" => "PDF".into(),
        "py" => "Python".into(),
        "cmd" | "bat" | "sh" | "ps1" => "Script".into(),
        "exe" | "msi" => "Application".into(),
        "dll" => "Library".into(),
        "csv" => "CSV".into(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" => "Image".into(),
        "txt" | "md" | "log" => "Text".into(),
        "zip" | "rar" | "7z" | "tar" | "gz" => "Archive".into(),
        "" => "No extension".into(),
        e => e.to_uppercase(),
    }
}

pub(crate) fn home(sub: &str) -> Option<PathBuf> {
    let h = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(h).join(sub))
}

pub(crate) fn launch_folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err("The destination folder no longer exists".into());
    }
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub(crate) fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("zipper"))
}

pub(crate) fn recent_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("recent.txt"))
}

pub(crate) fn load_recent() -> Vec<PathBuf> {
    recent_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| {
            s.lines()
                .map(PathBuf::from)
                .filter(|p| p.exists())
                .take(8)
                .collect()
        })
        .unwrap_or_default()
}

/// The licences of everything Zipper-R is built from (generated by `cargo about` in the release build).
pub(crate) const NOTICES: &str = include_str!("../THIRD-PARTY-NOTICES.txt");

/// Opens the third-party licence list: the copy installed next to the program if there is one,
/// otherwise the copy built into the program.
pub(crate) fn open_notices() -> Result<(), String> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("THIRD-PARTY-NOTICES.txt")))
        .filter(|p| p.is_file());
    let path = match beside {
        Some(p) => p,
        None => {
            let p = std::env::temp_dir().join("zipper-r-THIRD-PARTY-NOTICES.txt");
            std::fs::write(&p, NOTICES).map_err(|e| e.to_string())?;
            p
        }
    };
    launch_default(&path)
}

/// Opens the folder with crash reports (created if it does not exist yet).
pub(crate) fn open_crash_folder() -> Result<(), String> {
    let dir = crate::crash::crash_dir().ok_or("There is no settings folder on this system")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    launch_folder(&dir)
}

#[cfg(test)]
mod risky_tests {
    use super::*;

    #[test]
    fn programs_scripts_and_shortcuts_are_never_run_from_an_archive() {
        for ext in [
            "exe",
            "msi",
            "bat",
            "cmd",
            "com",
            "scr",
            "ps1",
            "vbs",
            "vbe",
            "js",
            "jse",
            "wsf",
            "hta",
            "jar",
            "lnk",
            "reg",
            "dll",
            "sh",
            "app",
            "pif",
            "cpl",
            "msc",
            "appx",
            "msix",
            // added in 0.9.0
            "url",
            "chm",
            "wsh",
            "ws",
            "psm1",
            "psd1",
            "ps1xml",
            "msp",
            "msh",
            "inf",
            "scf",
            "application",
            "gadget",
            "xbap",
            "library-ms",
            "settingcontent-ms",
            "appref-ms",
        ] {
            assert!(is_risky(ext), "{ext} must be refused");
            assert!(
                is_risky(&ext.to_uppercase()),
                "{ext} in capitals must be refused too"
            );
        }
        for ext in ["txt", "pdf", "docx", "xlsx", "png", "zip", "docm", "md", ""] {
            assert!(!is_risky(ext), "{ext} is an ordinary file");
        }
    }

    #[test]
    fn office_files_with_macros_get_a_warning_but_are_not_refused() {
        for ext in [
            "docm", "dotm", "xlsm", "xltm", "xlam", "pptm", "potm", "ppam", "DOCM",
        ] {
            assert!(can_contain_macros(ext), "{ext}");
            assert!(!is_risky(ext), "{ext} may be opened after the warning");
        }
        for ext in ["docx", "xlsx", "pptx", "doc", "xls", "txt", "exe"] {
            assert!(!can_contain_macros(ext), "{ext}");
        }
    }
}

/// "1 file", "2 files", "0 files": the number with the noun in the right form (regular plurals only).
pub(crate) fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

#[cfg(test)]
mod plural_tests {
    use super::plural;

    #[test]
    fn one_is_singular_everything_else_plural() {
        assert_eq!(plural(0, "file"), "0 files");
        assert_eq!(plural(1, "file"), "1 file");
        assert_eq!(plural(2, "folder"), "2 folders");
        assert_eq!(plural(1, "item"), "1 item");
        assert_eq!(plural(12, "archive"), "12 archives");
        assert_eq!(plural(1, "complete file"), "1 complete file");
    }
}
