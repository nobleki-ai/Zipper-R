//! Windows integration: right-click menu entries, file associations (current user only, no admin
//! rights) and the command-line actions those menu entries run. The registry parts only exist on
//! Windows; the command-line actions work everywhere.

use crate::archive::{self, CreateSpec, OutFmt};
use crate::extraction::{self, Conflict};
use crate::progress;
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub const ARCHIVE_EXTS: [&str; 10] = [
    "zip", "7z", "rar", "tar", "gz", "tgz", "xz", "zst", "iso", "cab",
];

/// What a menu entry or command-line option asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verb {
    ExtractHere,
    ExtractTo,
    CompressZip,
    Compress7z,
}

impl Verb {
    pub const ALL: [(Verb, &'static str); 4] = [
        (Verb::ExtractHere, "--extract-here"),
        (Verb::ExtractTo, "--extract-to"),
        (Verb::CompressZip, "--compress-zip"),
        (Verb::Compress7z, "--compress-7z"),
    ];

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn flag(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(v, _)| *v == self)
            .map(|(_, f)| *f)
            .unwrap_or("")
    }

    pub fn title(self) -> &'static str {
        match self {
            Verb::ExtractHere | Verb::ExtractTo => "Extracting",
            Verb::CompressZip | Verb::Compress7z => "Compressing",
        }
    }
}

/// A command line the menu produced: `--extract-here a.zip b.zip`, `--add folder`, …
#[derive(Clone, PartialEq, Debug)]
pub enum Cli {
    Run(Verb, Vec<PathBuf>),
    /// Open the Create dialog with these files and folders.
    Add(Vec<PathBuf>),
    /// Open this archive in the normal window.
    Open(PathBuf),
}

pub fn parse(args: &[String]) -> Option<Cli> {
    let flag = args.get(1)?.as_str();
    let paths = || {
        args[2..]
            .iter()
            .filter(|a| !a.is_empty())
            .map(PathBuf::from)
            .collect::<Vec<_>>()
    };
    if let Some((verb, _)) = Verb::ALL.iter().find(|(_, f)| *f == flag) {
        let p = paths();
        return (!p.is_empty()).then_some(Cli::Run(*verb, p));
    }
    match flag {
        "--add" => Some(Cli::Add(paths())).filter(|c| matches!(c, Cli::Add(p) if !p.is_empty())),
        "--open" => paths().into_iter().next().map(Cli::Open),
        _ => None,
    }
}

fn unique(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("endless range")
}

/// Where compressed output goes and what it is called: next to the first item; one item gives
/// `<item>.zip`, several give `<their folder>.zip` holding all of them.
pub fn compress_target(paths: &[PathBuf], ext: &str) -> PathBuf {
    let first = &paths[0];
    let dir = first.parent().map(Path::to_path_buf).unwrap_or_default();
    let name = if paths.len() == 1 {
        first
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        dir.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Archive".into())
    };
    let name = if paths.len() == 1 && first.is_file() {
        archive::base_name(first)
    } else {
        name
    };
    unique(dir.join(format!("{name}.{ext}")))
}

/// Runs a menu action to completion (on the worker thread, under the progress window).
pub fn run(verb: Verb, paths: &[PathBuf], password: &str) -> Result<String, String> {
    match verb {
        Verb::ExtractHere | Verb::ExtractTo => {
            let mut done = 0;
            for p in paths {
                progress::check().map_err(|e| e.to_string())?;
                let entries = archive::list(p, password)?;
                let parent = p
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("."));
                // "Extract to <name>\": one folder per archive, but never archiverchive (smart extract).
                let dest = if verb == Verb::ExtractTo {
                    let d = extraction::smart_destination(p, &entries, &[], &parent);
                    if d == parent { parent } else { unique(d) }
                } else {
                    parent
                };
                let created = !dest.exists();
                if let Err(e) = extraction::run(p, &dest, &[], password, &entries, Conflict::Rename)
                {
                    // Don't leave an empty folder behind (a retry with the right password reuses the name).
                    if created {
                        let _ = std::fs::remove_dir(&dest);
                    }
                    return Err(format!("{}: {e}", p.display()));
                }
                done += 1;
            }
            Ok(format!(
                "Extracted {}",
                crate::util::plural(done, "archive")
            ))
        }
        Verb::CompressZip | Verb::Compress7z => {
            let (fmt, ext) = if verb == Verb::CompressZip {
                (OutFmt::Zip, "zip")
            } else {
                (OutFmt::SevenZ, "7z")
            };
            let srcs = archive::expand_sources(paths)?;
            let dest = compress_target(paths, ext);
            let written = archive::create(&CreateSpec::new(dest.clone(), fmt), &srcs)?;
            Ok(format!(
                "Created {} ({})",
                written[0].display(),
                crate::util::plural(srcs.len(), "item")
            ))
        }
    }
}

#[cfg(windows)]
pub use registry::*;

#[cfg(windows)]
mod registry {
    use super::{ARCHIVE_EXTS, Verb};
    use std::path::{Path, PathBuf};
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

    /// Where per-user shell registrations live. Tests use a scratch location instead.
    pub const CLASSES: &str = "Software\\Classes";
    const PROGID: &str = "ZipperR.Archive";
    const BACKUP: &str = "ZipperR.PreviousDefault";

    #[derive(Clone, Copy, Default, PartialEq, Debug)]
    pub struct Status {
        pub menu: bool,
        pub assoc: bool,
    }

    fn root() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    fn put(path: &str, default: &str, icon: Option<&Path>) -> Result<RegKey, String> {
        let (k, _) = root()
            .create_subkey(path)
            .map_err(|e| format!("{path}: {e}"))?;
        k.set_value("", &default).map_err(|e| e.to_string())?;
        if let Some(i) = icon {
            k.set_value("Icon", &format!("\"{}\"", i.display()))
                .map_err(|e| e.to_string())?;
        }
        Ok(k)
    }

    fn command(base: &str, label: &str, exe: &Path, args: &str) -> Result<(), String> {
        put(base, label, Some(exe))?;
        put(
            &format!("{base}\\command"),
            &format!("\"{}\" {args}", exe.display()),
            None,
        )?;
        Ok(())
    }

    fn menu_keys(classes: &str) -> Vec<String> {
        let mut keys = vec![];
        for ext in ARCHIVE_EXTS {
            for v in ["ExtractHere", "ExtractTo", "Open"] {
                keys.push(format!(
                    "{classes}\\SystemFileAssociations\\.{ext}\\shell\\ZipperR.{v}"
                ));
            }
        }
        for v in ["Zip", "SevenZ", "Add"] {
            keys.push(format!("{classes}\\*\\shell\\ZipperR.{v}"));
            keys.push(format!("{classes}\\Directory\\shell\\ZipperR.{v}"));
        }
        keys
    }

    /// Adds "Extract here", "Extract to folder", "Open with Zipper-R" on archives and
    /// "Compress to ZIP / 7Z", "Add to archive…" on every file and folder.
    pub fn install_menu(classes: &str, exe: &Path) -> Result<(), String> {
        for ext in ARCHIVE_EXTS {
            let base = format!("{classes}\\SystemFileAssociations\\.{ext}\\shell");
            command(
                &format!("{base}\\ZipperR.ExtractHere"),
                "Extract here",
                exe,
                &format!("{} \"%1\"", Verb::ExtractHere.flag()),
            )?;
            command(
                &format!("{base}\\ZipperR.ExtractTo"),
                "Extract to folder \"<name>\\\"",
                exe,
                &format!("{} \"%1\"", Verb::ExtractTo.flag()),
            )?;
            command(
                &format!("{base}\\ZipperR.Open"),
                "Open with Zipper-R",
                exe,
                "--open \"%1\"",
            )?;
        }
        for target in ["*", "Directory"] {
            let base = format!("{classes}\\{target}\\shell");
            command(
                &format!("{base}\\ZipperR.Zip"),
                "Compress to <name>.zip",
                exe,
                &format!("{} \"%1\"", Verb::CompressZip.flag()),
            )?;
            command(
                &format!("{base}\\ZipperR.SevenZ"),
                "Compress to <name>.7z",
                exe,
                &format!("{} \"%1\"", Verb::Compress7z.flag()),
            )?;
            command(
                &format!("{base}\\ZipperR.Add"),
                "Add to archive…",
                exe,
                "--add \"%1\"",
            )?;
        }
        Ok(())
    }

    pub fn remove_menu(classes: &str) {
        for k in menu_keys(classes) {
            let _ = root().delete_subkey_all(k);
        }
    }

    /// Registers Zipper-R as a program for the archive types (and the default one where nothing is set).
    pub fn install_assoc(classes: &str, exe: &Path) -> Result<(), String> {
        let base = format!("{classes}\\{PROGID}");
        put(&base, "Zipper-R archive", None)?;
        put(
            &format!("{base}\\DefaultIcon"),
            &format!("\"{}\",0", exe.display()),
            None,
        )?;
        command(
            &format!("{base}\\shell\\open"),
            "Open with Zipper-R",
            exe,
            "--open \"%1\"",
        )?;
        for ext in ARCHIVE_EXTS {
            let ek = format!("{classes}\\.{ext}");
            let (k, _) = root()
                .create_subkey(&ek)
                .map_err(|e| format!("{ek}: {e}"))?;
            let (with, _) = k
                .create_subkey("OpenWithProgids")
                .map_err(|e| e.to_string())?;
            with.set_raw_value(
                PROGID,
                &winreg::RegValue {
                    bytes: vec![],
                    vtype: winreg::enums::REG_NONE,
                },
            )
            .map_err(|e| e.to_string())?;
            let current: String = k.get_value("").unwrap_or_default();
            if current.is_empty() {
                k.set_value("", &PROGID).map_err(|e| e.to_string())?;
            } else if current != PROGID {
                // Another program already owns the type: only offer ourselves in "Open with".
                k.set_value(BACKUP, &"").ok();
            }
        }
        Ok(())
    }

    pub fn remove_assoc(classes: &str) {
        let _ = root().delete_subkey_all(format!("{classes}\\{PROGID}"));
        for ext in ARCHIVE_EXTS {
            let ek = format!("{classes}\\.{ext}");
            let Ok(k) = root().open_subkey_with_flags(&ek, winreg::enums::KEY_ALL_ACCESS) else {
                continue;
            };
            if let Ok(with) =
                k.open_subkey_with_flags("OpenWithProgids", winreg::enums::KEY_ALL_ACCESS)
            {
                let _ = with.delete_value(PROGID);
            }
            let current: String = k.get_value("").unwrap_or_default();
            if current == PROGID {
                let _ = k.delete_value("");
            }
            let _ = k.delete_value(BACKUP);
            // Remove the type key again when nothing else lives in it.
            let empty = k.enum_keys().flatten().all(|s| {
                k.open_subkey(&s)
                    .map(|sk| sk.enum_values().next().is_none() && sk.enum_keys().next().is_none())
                    .unwrap_or(true)
            }) && k.enum_values().next().is_none();
            drop(k);
            if empty {
                let _ = root().delete_subkey_all(&ek);
            }
        }
    }

    pub fn remove_all(classes: &str) {
        remove_menu(classes);
        remove_assoc(classes);
    }

    pub fn status(classes: &str) -> Status {
        let has = |p: String| root().open_subkey_with_flags(p, KEY_READ).is_ok();
        Status {
            menu: has(format!("{classes}\\*\\shell\\ZipperR.Zip"))
                && has(format!(
                    "{classes}\\SystemFileAssociations\\.zip\\shell\\ZipperR.ExtractHere"
                )),
            assoc: has(format!("{classes}\\{PROGID}")),
        }
    }

    /// Tells Explorer the associations changed so icons and menus refresh.
    pub fn notify_changed() {
        use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
        // SAFETY: a documented call with no pointers.
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED as i32,
                SHCNF_IDLIST,
                std::ptr::null(),
                std::ptr::null(),
            )
        };
    }

    // ---- several selected items arrive as several processes; the first one collects them all ----

    /// A menu verb is started once per selected file. The first process becomes the "leader": it
    /// waits briefly while the others drop their path into a queue file and exit, then handles all
    /// of them together. Returns `None` for a process that only handed its path over.
    pub fn gather(verb: &str, mine: Vec<PathBuf>) -> Option<Vec<PathBuf>> {
        gather_in(
            &std::env::temp_dir(),
            verb,
            mine,
            std::time::Duration::from_millis(700),
        )
    }

    pub fn gather_in(
        dir: &Path,
        verb: &str,
        mine: Vec<PathBuf>,
        wait: std::time::Duration,
    ) -> Option<Vec<PathBuf>> {
        use std::io::Write;
        let tag = verb.trim_start_matches('-');
        let lock = dir.join(format!("zipper-r-{tag}.lock"));
        let queue = dir.join(format!("zipper-r-{tag}.queue"));
        // A lock left behind by a crash is ignored after a few seconds.
        let stale = std::fs::metadata(&lock)
            .and_then(|m| m.modified())
            .map(|m| m.elapsed().unwrap_or_default() > std::time::Duration::from_secs(10))
            .unwrap_or(false);
        if stale {
            let _ = std::fs::remove_file(&lock);
            let _ = std::fs::remove_file(&queue);
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(_) => {
                std::thread::sleep(wait);
                let text = std::fs::read_to_string(&queue).unwrap_or_default();
                let _ = std::fs::remove_file(&queue);
                let _ = std::fs::remove_file(&lock);
                let mut all = mine;
                all.extend(text.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
                all.sort();
                all.dedup();
                Some(all)
            }
            Err(_) => {
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&queue)
                {
                    for p in &mine {
                        let _ = writeln!(f, "{}", p.display());
                    }
                }
                None
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn scratch() -> String {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!(
            "Software\\ZipperR-Test-{}-{stamp}\\Classes",
            std::process::id()
        )
    }

    fn cleanup(classes: &str) {
        let top = classes.trim_end_matches("\\Classes");
        let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey_all(top);
    }

    fn value(path: &str) -> Option<String> {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(path)
            .ok()?
            .get_value("")
            .ok()
    }

    #[test]
    fn right_click_menu_can_be_added_and_removed() {
        let classes = scratch();
        let exe = PathBuf::from("C:\\Apps\\Zipper R\\zipper.exe");
        assert_eq!(
            status(&classes),
            Status::default(),
            "nothing is changed until asked"
        );
        install_menu(&classes, &exe).unwrap();
        let st = status(&classes);
        assert!(st.menu && !st.assoc);
        assert_eq!(
            value(&format!(
                "{classes}\\SystemFileAssociations\\.7z\\shell\\ZipperR.ExtractHere\\command"
            ))
            .unwrap(),
            "\"C:\\Apps\\Zipper R\\zipper.exe\" --extract-here \"%1\""
        );
        assert_eq!(
            value(&format!("{classes}\\*\\shell\\ZipperR.Zip\\command")).unwrap(),
            "\"C:\\Apps\\Zipper R\\zipper.exe\" --compress-zip \"%1\""
        );
        assert_eq!(
            value(&format!(
                "{classes}\\Directory\\shell\\ZipperR.Add\\command"
            ))
            .unwrap(),
            "\"C:\\Apps\\Zipper R\\zipper.exe\" --add \"%1\""
        );
        assert_eq!(
            value(&format!(
                "{classes}\\SystemFileAssociations\\.iso\\shell\\ZipperR.Open"
            ))
            .unwrap(),
            "Open with Zipper-R"
        );
        remove_menu(&classes);
        assert_eq!(status(&classes), Status::default());
        cleanup(&classes);
    }

    #[test]
    fn file_associations_are_added_removed_and_never_steal_an_existing_default() {
        let classes = scratch();
        let exe = PathBuf::from("C:\\Apps\\zipper.exe");
        // .rar already belongs to another program; .zip has no owner.
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let (rar, _) = hkcu.create_subkey(format!("{classes}\\.rar")).unwrap();
        rar.set_value("", &"OtherApp.rar").unwrap();
        install_assoc(&classes, &exe).unwrap();
        assert!(status(&classes).assoc);
        assert_eq!(
            value(&format!("{classes}\\.zip")).unwrap(),
            "ZipperR.Archive"
        );
        assert_eq!(
            value(&format!("{classes}\\.rar")).unwrap(),
            "OtherApp.rar",
            "an existing owner is kept"
        );
        assert!(
            hkcu.open_subkey(format!("{classes}\\.rar\\OpenWithProgids"))
                .unwrap()
                .get_raw_value("ZipperR.Archive")
                .is_ok()
        );
        assert_eq!(
            value(&format!("{classes}\\ZipperR.Archive\\shell\\open\\command")).unwrap(),
            "\"C:\\Apps\\zipper.exe\" --open \"%1\""
        );
        remove_assoc(&classes);
        assert!(!status(&classes).assoc);
        assert_eq!(
            value(&format!("{classes}\\.rar")).unwrap(),
            "OtherApp.rar",
            "the other program is untouched"
        );
        assert!(
            hkcu.open_subkey(format!("{classes}\\.zip")).is_err(),
            "our own entries are gone"
        );
        cleanup(&classes);
    }

    #[test]
    fn remove_all_clears_everything() {
        let classes = scratch();
        let exe = PathBuf::from("C:\\z.exe");
        install_menu(&classes, &exe).unwrap();
        install_assoc(&classes, &exe).unwrap();
        remove_all(&classes);
        assert_eq!(status(&classes), Status::default());
        cleanup(&classes);
    }

    #[test]
    fn selected_items_started_as_separate_processes_are_collected_by_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let d2 = dir.path().to_path_buf();
        let leader = std::thread::spawn(move || {
            gather_in(
                &d2,
                "--compress-zip",
                vec![PathBuf::from("a")],
                std::time::Duration::from_millis(600),
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(
            gather_in(
                dir.path(),
                "--compress-zip",
                vec![PathBuf::from("b")],
                std::time::Duration::ZERO
            )
            .is_none()
        );
        assert!(
            gather_in(
                dir.path(),
                "--compress-zip",
                vec![PathBuf::from("c")],
                std::time::Duration::ZERO
            )
            .is_none()
        );
        assert_eq!(
            leader.join().unwrap().unwrap(),
            vec![PathBuf::from("a"), PathBuf::from("b"), PathBuf::from("c")]
        );
        // The queue is cleaned up, so the next selection starts fresh.
        assert_eq!(
            gather_in(
                dir.path(),
                "--compress-zip",
                vec![PathBuf::from("z")],
                std::time::Duration::ZERO
            )
            .unwrap(),
            vec![PathBuf::from("z")]
        );
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        std::iter::once("zipper")
            .chain(v.iter().copied())
            .map(String::from)
            .collect()
    }

    fn sample_tree(root: &Path) -> PathBuf {
        let folder = root.join("proj");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("a.txt"), "hello").unwrap();
        std::fs::write(folder.join("sub/b.txt"), "world").unwrap();
        folder
    }

    #[test]
    fn command_lines_from_the_menu_are_understood() {
        assert_eq!(
            parse(&args(&["--extract-here", "a.zip", "b.7z"])),
            Some(Cli::Run(
                Verb::ExtractHere,
                vec!["a.zip".into(), "b.7z".into()]
            ))
        );
        assert_eq!(
            parse(&args(&["--extract-to", "a.zip"])),
            Some(Cli::Run(Verb::ExtractTo, vec!["a.zip".into()]))
        );
        assert_eq!(
            parse(&args(&["--compress-zip", "x", "y"])),
            Some(Cli::Run(Verb::CompressZip, vec!["x".into(), "y".into()]))
        );
        assert_eq!(
            parse(&args(&["--compress-7z", "x"])),
            Some(Cli::Run(Verb::Compress7z, vec!["x".into()]))
        );
        assert_eq!(
            parse(&args(&["--add", "f1", "f2"])),
            Some(Cli::Add(vec!["f1".into(), "f2".into()]))
        );
        assert_eq!(
            parse(&args(&["--open", "a.zip"])),
            Some(Cli::Open("a.zip".into()))
        );
        assert_eq!(
            parse(&args(&["--extract-here"])),
            None,
            "no paths, nothing to do"
        );
        assert_eq!(parse(&args(&["--screenshot", "x.png"])), None);
        assert_eq!(parse(&args(&[])), None);
    }

    #[test]
    fn compress_to_zip_and_7z_work_on_a_folder_and_on_several_items() {
        let dir = tempfile::tempdir().unwrap();
        let folder = sample_tree(dir.path());
        let msg = run(Verb::CompressZip, std::slice::from_ref(&folder), "").unwrap();
        assert!(msg.contains("proj.zip"), "{msg}");
        let names: Vec<String> = archive::list(&dir.path().join("proj.zip"), "")
            .unwrap()
            .iter()
            .map(|e| e.path.clone())
            .collect();
        assert!(names.contains(&"proj/sub/b.txt".to_string()), "{names:?}");
        // Running it again never overwrites the first archive.
        run(Verb::CompressZip, std::slice::from_ref(&folder), "").unwrap();
        assert!(dir.path().join("proj (2).zip").exists());
        // 7z of one file is named after the file.
        run(Verb::Compress7z, &[folder.join("a.txt")], "").unwrap();
        assert!(dir.path().join("a.7z").exists() || folder.join("a.7z").exists());
        // Several items go into one archive named after their folder.
        let two = [folder.join("a.txt"), folder.join("sub")];
        run(Verb::Compress7z, &two, "").unwrap();
        let made = folder.join("proj.7z");
        let names: Vec<String> = archive::list(&made, "")
            .unwrap()
            .iter()
            .map(|e| e.path.clone())
            .collect();
        assert!(
            names.contains(&"a.txt".to_string()) && names.contains(&"sub/b.txt".to_string()),
            "{names:?}"
        );
    }

    #[test]
    fn extract_here_and_extract_to_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = sample_tree(dir.path());
        run(Verb::CompressZip, std::slice::from_ref(&folder), "").unwrap();
        let out = tempfile::tempdir().unwrap();
        let copy = out.path().join("proj.zip");
        std::fs::copy(dir.path().join("proj.zip"), &copy).unwrap();
        // "Extract here" puts the contents next to the archive; existing files are not overwritten.
        run(Verb::ExtractHere, std::slice::from_ref(&copy), "").unwrap();
        assert_eq!(
            std::fs::read_to_string(out.path().join("proj/a.txt")).unwrap(),
            "hello"
        );
        run(Verb::ExtractHere, std::slice::from_ref(&copy), "").unwrap();
        assert!(
            out.path().join("proj/a (1).txt").exists(),
            "second run keeps the first copy"
        );
        // An archive with loose files gets a folder named after it ...
        let loose = out.path().join("loose.zip");
        run(
            Verb::CompressZip,
            &[folder.join("a.txt"), folder.join("sub")],
            "",
        )
        .unwrap();
        std::fs::copy(folder.join("proj.zip"), &loose).unwrap();
        run(Verb::ExtractTo, std::slice::from_ref(&loose), "").unwrap();
        assert_eq!(
            std::fs::read_to_string(out.path().join("loose/sub/b.txt")).unwrap(),
            "world"
        );
        // ... while one with a single top folder is extracted as it is: no proj\proj\ doubling.
        let single = tempfile::tempdir().unwrap();
        let again = single.path().join("proj.zip");
        std::fs::copy(dir.path().join("proj.zip"), &again).unwrap();
        run(Verb::ExtractTo, std::slice::from_ref(&again), "").unwrap();
        assert_eq!(
            std::fs::read_to_string(single.path().join("proj/a.txt")).unwrap(),
            "hello"
        );
        assert!(!single.path().join("proj/proj").exists());
    }

    #[test]
    fn extract_needs_the_password_of_a_protected_archive() {
        let dir = tempfile::tempdir().unwrap();
        let folder = sample_tree(dir.path());
        let srcs = archive::expand_sources(&[folder.join("a.txt"), folder.join("sub")]).unwrap();
        let mut spec = CreateSpec::new(dir.path().join("locked.zip"), OutFmt::Zip);
        spec.password = "pw".into();
        archive::create(&spec, &srcs).unwrap();
        let locked = [dir.path().join("locked.zip")];
        assert!(run(Verb::ExtractTo, &locked, "").is_err());
        run(Verb::ExtractTo, &locked, "pw").unwrap();
        let found = walkdir_names(dir.path());
        assert!(dir.path().join("locked/a.txt").exists(), "{found:?}");
    }

    #[test]
    fn archive_names_lose_all_their_extensions() {
        assert_eq!(
            archive::base_name(Path::new("C:\\x\\photos.tar.gz")),
            "photos"
        );
        assert_eq!(archive::base_name(Path::new("a.zip")), "a");
        assert_eq!(archive::base_name(Path::new("my.backup.7z")), "my.backup");
        // Folder separators of either kind, on every system.
        assert_eq!(
            archive::base_name(Path::new("/home/me/Photos/holiday.TAR.GZ")),
            "holiday"
        );
        assert_eq!(
            archive::base_name(Path::new(r"D:\Downloads\a.b.zip")),
            "a.b"
        );
        assert_eq!(archive::base_name(Path::new("")), "");
    }
    fn walkdir_names(p: &Path) -> Vec<String> {
        let mut v = vec![];
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            v.push(e.path().display().to_string());
            if e.path().is_dir() {
                v.extend(walkdir_names(&e.path()));
            }
        }
        v
    }
}

/// `--register-shell [--menu] [--assoc]` (given by the Windows installer for the ticked tasks):
/// `Some((menu, assoc))`; with neither option both are meant.
pub fn parse_register(args: &[String]) -> Option<(bool, bool)> {
    if !args.iter().any(|a| a == "--register-shell") {
        return None;
    }
    let (menu, assoc) = (
        args.iter().any(|a| a == "--menu"),
        args.iter().any(|a| a == "--assoc"),
    );
    Some(if menu || assoc {
        (menu, assoc)
    } else {
        (true, true)
    })
}

/// Adds the chosen entries for the current user (the same code as Settings > Integration).
#[cfg(windows)]
pub fn register(menu: bool, assoc: bool, classes: &str, exe: &Path) -> Result<(), String> {
    if menu {
        install_menu(classes, exe)?;
    }
    if assoc {
        install_assoc(classes, exe)?;
    }
    Ok(())
}

#[cfg(test)]
mod register_tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        std::iter::once("zipper-r")
            .chain(v.iter().copied())
            .map(String::from)
            .collect()
    }

    #[test]
    fn the_installer_options_are_understood() {
        assert_eq!(
            parse_register(&args(&["--register-shell", "--menu"])),
            Some((true, false))
        );
        assert_eq!(
            parse_register(&args(&["--register-shell", "--assoc"])),
            Some((false, true))
        );
        assert_eq!(
            parse_register(&args(&["--register-shell", "--menu", "--assoc"])),
            Some((true, true))
        );
        assert_eq!(
            parse_register(&args(&["--register-shell"])),
            Some((true, true))
        );
        assert_eq!(parse_register(&args(&["--menu"])), None);
        assert_eq!(parse_register(&args(&[])), None);
    }

    #[cfg(windows)]
    #[test]
    fn registering_adds_only_the_ticked_parts_and_unregistering_removes_them() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let classes = format!(
            r"Software\ZipperR-RegTest-{}-{stamp}\Classes",
            std::process::id()
        );
        let exe = PathBuf::from("C:/Apps/zipper-r.exe");
        let top = classes.trim_end_matches(r"\Classes").to_string();
        register(true, false, &classes, &exe).unwrap();
        assert_eq!(
            status(&classes),
            Status {
                menu: true,
                assoc: false
            }
        );
        register(false, true, &classes, &exe).unwrap();
        assert_eq!(
            status(&classes),
            Status {
                menu: true,
                assoc: true
            }
        );
        remove_all(&classes);
        assert_eq!(status(&classes), Status::default());
        register(false, true, &classes, &exe).unwrap();
        assert_eq!(
            status(&classes),
            Status {
                menu: false,
                assoc: true
            }
        );
        let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey_all(top);
    }
}
