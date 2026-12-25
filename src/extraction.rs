use crate::{archive, progress};
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Conflict {
    #[default]
    Skip,
    Replace,
    Rename,
}

impl Conflict {
    pub const ALL: [Self; 3] = [Self::Skip, Self::Replace, Self::Rename];

    pub fn label(self) -> &'static str {
        match self {
            Self::Skip => "Skip existing files",
            Self::Replace => "Replace existing files",
            Self::Rename => "Rename extracted files",
        }
    }
}

// ---- Mark of the Web ---------------------------------------------------------------------
// Files downloaded from the internet carry a hidden "Zone.Identifier" stream (Windows). Like
// Windows' own zip tool, files taken out of such an archive get the same mark, so SmartScreen
// and Office Protected View still treat them with care.

static MOTW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_motw(on: bool) {
    MOTW.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn motw_enabled() -> bool {
    MOTW.load(std::sync::atomic::Ordering::Relaxed)
}

fn zone_stream(path: &Path) -> std::ffi::OsString {
    let mut s = path.as_os_str().to_os_string();
    s.push(":Zone.Identifier");
    s
}

/// The archive's Zone.Identifier contents, when it was downloaded and the setting is on.
pub fn read_zone(archive: &Path) -> Option<Vec<u8>> {
    if !cfg!(windows) || !motw_enabled() {
        return None;
    }
    std::fs::read(zone_stream(archive))
        .ok()
        .filter(|z| !z.is_empty())
}

/// Copies the mark onto an extracted file. A file system without streams (FAT) just stays unmarked.
pub fn mark_file(zone: &[u8], target: &Path) {
    if cfg!(windows) {
        let _ = std::fs::write(zone_stream(target), zone);
    }
}

/// Marks `target` the way `archive` is marked (used for files opened by double-click).
pub fn copy_zone(archive: &Path, target: &Path) {
    if let Some(z) = read_zone(archive) {
        mark_file(&z, target);
    }
}

pub struct Report {
    pub destination: PathBuf,
    pub written: usize,
    pub skipped: usize,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Names Windows keeps for devices, with any extension: `CON`, `NUL.txt`, `COM1`, `LPT¹`, `CONIN$`…
/// Writing such a file would talk to the device instead of making a file, so they are refused.
/// (Checked on every system so the rule is tested everywhere; it is applied on Windows.)
#[cfg(any(windows, test))]
fn is_reserved_windows_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        s => {
            let mut chars = s.chars();
            let head: String = chars.by_ref().take(3).collect();
            (head == "COM" || head == "LPT")
                && matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³'))
                && chars.next().is_none()
        }
    }
}

fn relative(name: &str) -> Result<PathBuf, String> {
    let normalized = name.replace('\\', "/");
    let path =
        archive::safe_rel(&normalized).ok_or_else(|| format!("Unsafe archive path: {name}"))?;
    if normalized.starts_with('/') || !path.components().all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!("Unsafe archive path: {name}"));
    }
    #[cfg(windows)]
    for component in path.components() {
        let name = component.as_os_str().to_string_lossy();
        if name.ends_with([' ', '.'])
            || name.contains(['<', '>', '"', '|', '?', '*'])
            || name.chars().any(|c| c < ' ')
            || is_reserved_windows_name(&name)
        {
            return Err(format!("Unsafe Windows filename: {name}"));
        }
    }
    Ok(path)
}

fn linked(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn metadata(path: &Path) -> Result<Option<std::fs::Metadata>, String> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn checked_target(root: &Path, rel: &Path) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    for component in rel.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err("Unsafe destination path".into());
        }
        path.push(component);
        if let Some(meta) = metadata(&path)?
            && linked(&meta)
        {
            return Err(format!(
                "Extraction through a link is not allowed: {}",
                path.display()
            ));
        }
    }
    Ok(path)
}

fn space_required(required: u64, available: u64) -> Result<(), String> {
    if required > available {
        Err(format!(
            "Not enough free space: need at least {required} bytes, but only {available} bytes are available. Nothing was extracted."
        ))
    } else {
        Ok(())
    }
}

fn collect(root: &Path, rel: &Path, output: &mut Vec<(PathBuf, bool)>) -> Result<(), String> {
    progress::check().map_err(error)?;
    for entry in std::fs::read_dir(root.join(rel)).map_err(error)? {
        let entry = entry.map_err(error)?;
        let path = rel.join(entry.file_name());
        let meta = std::fs::symlink_metadata(entry.path()).map_err(error)?;
        if linked(&meta) || (!meta.is_file() && !meta.is_dir()) {
            return Err(format!(
                "Unsupported extracted link or special file: {}",
                path.display()
            ));
        }
        output.push((path.clone(), meta.is_dir()));
        if meta.is_dir() {
            collect(root, &path, output)?;
        }
    }
    Ok(())
}

fn numbered(target: &Path, number: u64) -> PathBuf {
    let mut name = target.file_stem().unwrap_or_default().to_os_string();
    name.push(format!(" ({number})"));
    if let Some(ext) = target.extension() {
        name.push(".");
        name.push(ext);
    }
    target.with_file_name(name)
}

fn publish_file(source: PathBuf, target: &Path, policy: Conflict) -> Result<bool, String> {
    let mut temp = tempfile::TempPath::try_from_path(source).map_err(error)?;
    // The staging directory owns cleanup, including failed publication attempts.
    temp.disable_cleanup(true);
    let mut candidate = target.to_path_buf();
    let mut number = 0u64;
    loop {
        progress::check().map_err(error)?;
        // A directory collision can be reported as AccessDenied rather than AlreadyExists on Windows.
        if policy == Conflict::Rename && metadata(&candidate)?.is_some() {
            number = number.checked_add(1).ok_or("Too many filename conflicts")?;
            candidate = numbered(target, number);
            continue;
        }
        let result = if policy == Conflict::Replace {
            temp.persist(&candidate)
        } else {
            temp.persist_noclobber(&candidate)
        };
        match result {
            Ok(()) => return Ok(true),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                temp = e.path;
                if policy == Conflict::Skip {
                    return Ok(false);
                }
                if policy != Conflict::Rename {
                    return Err(format!("Could not replace {}", candidate.display()));
                }
                number = number.checked_add(1).ok_or("Too many filename conflicts")?;
                candidate = numbered(target, number);
            }
            Err(e) => {
                return Err(format!(
                    "Could not save {}: {}",
                    candidate.display(),
                    e.error
                ));
            }
        }
    }
}

pub fn run(
    archive_path: &Path,
    destination: &Path,
    selected: &[String],
    password: &str,
    entries: &[archive::Entry],
    policy: Conflict,
) -> Result<Report, String> {
    progress::check().map_err(error)?;
    let chosen: Vec<_> = entries
        .iter()
        .filter(|e| selected.is_empty() || archive::matches(&e.path, selected))
        .collect();
    if !selected.is_empty() && chosen.is_empty() {
        return Err("The selected paths were not found".into());
    }
    let mut required = 0u64;
    let mut paths = std::collections::HashSet::new();
    for entry in &chosen {
        if entry.is_dir && entry.path.trim_matches(['.', '/', '\\']).is_empty() {
            continue;
        }
        let rel = relative(&entry.path)?;
        let key = rel.to_string_lossy().to_string();
        #[cfg(windows)]
        let key = key.to_lowercase();
        if !entry.is_dir && !paths.insert(key) {
            return Err(format!(
                "Duplicate destination filename in archive: {}",
                entry.path
            ));
        }
        if !entry.is_dir {
            required = required
                .checked_add(entry.size)
                .ok_or("Extracted size exceeds the supported limit")?;
        }
    }
    // Resolve the chosen root, but never follow links beneath it.
    std::fs::create_dir_all(destination).map_err(error)?;
    let root = std::fs::canonicalize(destination).map_err(error)?;
    space_required(
        required,
        fs2::available_space(&root).map_err(|e| format!("Could not check free space: {e}"))?,
    )?;
    let original = std::fs::canonicalize(archive_path).map_err(error)?;
    for entry in &chosen {
        if entry.is_dir && entry.path.trim_matches(['.', '/', '\\']).is_empty() {
            continue;
        }
        let target = checked_target(&root, &relative(&entry.path)?)?;
        if target == original
            || (metadata(&target)?.is_some()
                && std::fs::canonicalize(&target).map_err(error)? == original)
        {
            return Err(
                "The destination would overwrite the open archive. Choose another folder.".into(),
            );
        }
    }
    progress::set_packed(
        chosen
            .iter()
            .filter(|e| !e.is_dir)
            .filter_map(|e| e.packed.map(|p| (e.path.clone(), p))),
    );
    let zone = read_zone(archive_path);
    let stage = tempfile::Builder::new()
        .prefix(".zipper-extract-")
        .tempdir_in(&root)
        .map_err(error)?;
    let mut written = 0;
    let mut skipped = 0;
    let result = (|| {
        archive::extract(archive_path, stage.path(), selected, password)?;
        progress::check().map_err(error)?;
        let mut output = Vec::new();
        collect(stage.path(), Path::new(""), &mut output)?;
        let unknown_size = matches!(
            archive::kind(archive_path),
            archive::Kind::Gz
                | archive::Kind::Bz2
                | archive::Kind::Xz
                | archive::Kind::Zst
                | archive::Kind::Lz4
        );
        for entry in chosen.iter().filter(|e| !e.is_dir) {
            let rel = relative(&entry.path)?;
            let meta = std::fs::symlink_metadata(stage.path().join(&rel))
                .map_err(|e| format!("Expected file was not extracted: {}: {e}", entry.path))?;
            if !meta.is_file() || (!unknown_size && meta.len() != entry.size) {
                return Err(format!(
                    "Incomplete extracted file: {} (expected {} bytes, found {})",
                    entry.path,
                    entry.size,
                    meta.len()
                ));
            }
        }
        // Validate every final path before publishing any files.
        for (rel, _) in &output {
            checked_target(&root, &relative(&rel.to_string_lossy())?)?;
        }
        progress::phase(
            "Saving completed files",
            0,
            output.iter().filter(|(_, dir)| !dir).count(),
        );
        for (rel, is_dir) in output {
            progress::check().map_err(error)?;
            let target = checked_target(&root, &rel)?;
            if is_dir {
                std::fs::create_dir_all(target).map_err(error)?;
            } else {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(error)?;
                }
                if policy == Conflict::Skip && metadata(&target)?.is_some() {
                    skipped += 1;
                } else {
                    if let Some(z) = &zone {
                        mark_file(z, &stage.path().join(&rel));
                    }
                    if publish_file(stage.path().join(&rel), &target, policy)? {
                        written += 1;
                    } else {
                        skipped += 1;
                    }
                }
                progress::finish_file();
            }
        }
        Ok(())
    })();
    let stage_path = stage.path().display().to_string();
    let cleanup = stage
        .close()
        .map_err(|e| format!("Could not remove temporary extraction files at {stage_path}: {e}"));
    match (result, cleanup) {
        (Ok(()), Ok(())) => Ok(Report {
            destination: std::path::absolute(destination).map_err(error)?,
            written,
            skipped,
        }),
        (result, cleanup) => {
            let mut messages = vec![format!(
                "{} saved; {skipped} skipped. Existing replacements already completed are kept; this is not a full rollback.",
                crate::util::plural(written, "complete file")
            )];
            if let Err(e) = result {
                messages.push(e);
            }
            if let Err(e) = cleanup {
                messages.push(e);
            } else {
                messages.push("Incomplete temporary files were removed.".into());
            }
            Err(messages.join(" "))
        }
    }
}
// ---- Smart extract and batch extraction -----------------------------------------------------

/// Where to unpack so there is never an `archive\archive\` doubling: an archive with a single top
/// folder goes straight into `destination`, anything else into a new folder named after the archive.
pub fn smart_destination(
    archive_path: &Path,
    entries: &[archive::Entry],
    selected: &[String],
    destination: &Path,
) -> PathBuf {
    let tops: std::collections::BTreeSet<&str> = entries
        .iter()
        .filter(|e| {
            !e.path.is_empty()
                && e.path != "."
                && (selected.is_empty() || archive::matches(&e.path, selected))
        })
        .filter_map(|e| e.path.split('/').next())
        .collect();
    let single_folder = tops.len() == 1 && {
        let top = *tops.iter().next().expect("one element");
        entries
            .iter()
            .any(|e| e.path == top && e.is_dir || e.path.starts_with(&format!("{top}/")))
    };
    if single_folder {
        destination.to_path_buf()
    } else {
        destination.join(archive::base_name(archive_path))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Done { destination: PathBuf, files: usize },
    PasswordNeeded,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct BatchItem {
    pub archive: PathBuf,
    pub outcome: Outcome,
}

fn needs_password(e: &str) -> bool {
    e.to_lowercase().contains("password")
}

/// Extracts every archive to its own folder (next to it, or under `into`). Passwords from
/// `passwords` are tried on protected ones. One failure never stops the others.
pub fn batch(
    archives: &[PathBuf],
    into: Option<&Path>,
    smart: bool,
    passwords: &[String],
) -> Vec<BatchItem> {
    let mut out = vec![];
    for (i, p) in archives.iter().enumerate() {
        progress::overall(
            &format!("Extracting archive {} of {}", i + 1, archives.len()),
            archives.len(),
            i,
        );
        if let Err(e) = progress::check() {
            out.push(BatchItem {
                archive: p.clone(),
                outcome: Outcome::Failed(error(e)),
            });
            continue;
        }
        let outcome = batch_one(p, into, smart, passwords);
        progress::finish_file();
        out.push(BatchItem {
            archive: p.clone(),
            outcome,
        });
    }
    out
}

fn batch_one(p: &Path, into: Option<&Path>, smart: bool, passwords: &[String]) -> Outcome {
    let mut pw = String::new();
    let mut entries = match archive::list(p, "") {
        Ok(v) => v,
        Err(e) if needs_password(&e) => {
            let Some((good, v)) = passwords
                .iter()
                .find_map(|c| archive::list(p, c).ok().map(|v| (c.clone(), v)))
            else {
                return Outcome::PasswordNeeded;
            };
            pw = good;
            v
        }
        Err(e) => return Outcome::Failed(e),
    };
    entries.retain(|e| !e.path.is_empty() && e.path != ".");
    if pw.is_empty() && archive::is_encrypted(&entries) && !archive::check_password(p, &entries, "")
    {
        match passwords
            .iter()
            .find(|c| archive::check_password(p, &entries, c))
        {
            Some(good) => pw = good.clone(),
            None => return Outcome::PasswordNeeded,
        }
    }
    let base = match into {
        Some(d) => d.to_path_buf(),
        None => p
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    let dest = if smart {
        smart_destination(p, &entries, &[], &base)
    } else {
        base.join(archive::base_name(p))
    };
    let files = entries.iter().filter(|e| !e.is_dir).count();
    progress::note(&p.file_name().unwrap_or_default().to_string_lossy());
    match run(p, &dest, &[], &pw, &entries, Conflict::Rename) {
        Ok(r) => Outcome::Done {
            destination: r.destination,
            files,
        },
        Err(e) if needs_password(&e) => Outcome::PasswordNeeded,
        Err(e) => Outcome::Failed(e),
    }
}

/// "3 extracted, 1 needs a password, 1 failed" plus one line for each problem.
pub fn summary(items: &[BatchItem]) -> String {
    let ok = items
        .iter()
        .filter(|i| matches!(i.outcome, Outcome::Done { .. }))
        .count();
    let pw = items
        .iter()
        .filter(|i| i.outcome == Outcome::PasswordNeeded)
        .count();
    let bad = items.len() - ok - pw;
    let mut s = format!("{ok} extracted OK, {pw} need a password, {bad} failed");
    for i in items {
        let name = i.archive.file_name().unwrap_or_default().to_string_lossy();
        match &i.outcome {
            Outcome::PasswordNeeded => s.push_str(&format!("\nPassword needed: {name}")),
            Outcome::Failed(e) => s.push_str(&format!("\nFailed: {name} — {e}")),
            Outcome::Done { .. } => {}
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_space_threshold_and_unsafe_paths() {
        assert!(space_required(10, 9).is_err());
        assert!(space_required(10, 10).is_ok());
        assert!(relative("../escape").is_err());
        assert!(relative("C:\\escape").is_err());
        assert!(relative("/escape").is_err());
    }

    #[test]
    fn extraction_policies_preserve_or_replace_and_rename_without_collisions() {
        let temp = tempfile::tempdir_in("target").unwrap();
        let zip = temp.path().join("sample.zip");
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        writer
            .start_file("readme.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"new data").unwrap();
        writer.finish().unwrap();
        let entries = archive::list(&zip, "").unwrap();
        for policy in Conflict::ALL {
            let dest = temp.path().join(policy.label());
            std::fs::create_dir(&dest).unwrap();
            std::fs::write(dest.join("readme.txt"), b"original").unwrap();
            std::fs::write(dest.join("readme (1).txt"), b"reserved").unwrap();
            let report = run(&zip, &dest, &[], "", &entries, policy).unwrap();
            assert_eq!(report.skipped, usize::from(policy == Conflict::Skip));
            assert_eq!(
                std::fs::read(dest.join("readme.txt")).unwrap(),
                if policy == Conflict::Replace {
                    b"new data"
                } else {
                    b"original"
                }
            );
            assert_eq!(
                std::fs::read(dest.join("readme (1).txt")).unwrap(),
                b"reserved"
            );
            if policy == Conflict::Rename {
                assert_eq!(
                    std::fs::read(dest.join("readme (2).txt")).unwrap(),
                    b"new data"
                );
            }
            assert!(!std::fs::read_dir(&dest).unwrap().any(|e| {
                e.unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".zipper-extract-")
            }));
        }
    }

    #[test]
    fn partially_decoded_zip_is_cleaned_and_selected_files_stay_targeted() {
        use std::io::Write;
        let temp = tempfile::tempdir_in("target").unwrap();
        let zip = temp.path().join("sample.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("readme.txt", options).unwrap();
        writer.write_all(b"new data").unwrap();
        writer.start_file("last.txt", options).unwrap();
        let payload = b"corrupt-me-after-the-first-file";
        writer.write_all(payload).unwrap();
        writer.finish().unwrap();
        let entries = archive::list(&zip, "").unwrap();
        let mut bytes = std::fs::read(&zip).unwrap();
        let offset = bytes
            .windows(payload.len())
            .position(|w| w == payload)
            .unwrap();
        bytes[offset] ^= 1;
        std::fs::write(&zip, bytes).unwrap();
        let dest = temp.path().join("out");
        std::fs::create_dir(&dest).unwrap();
        std::fs::write(dest.join("readme.txt"), b"original").unwrap();
        assert!(run(&zip, &dest, &[], "", &entries, Conflict::Replace).is_err());
        assert_eq!(std::fs::read(dest.join("readme.txt")).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
        let report = run(
            &zip,
            &dest,
            &["readme.txt".into()],
            "",
            &entries,
            Conflict::Replace,
        )
        .unwrap();
        assert_eq!((report.written, report.skipped), (1, 0));
        assert_eq!(std::fs::read(dest.join("readme.txt")).unwrap(), b"new data");
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
        let mut wrong_sizes = entries.clone();
        wrong_sizes[0].size += 1;
        assert!(
            run(
                &zip,
                &dest,
                &["readme.txt".into()],
                "",
                &wrong_sizes,
                Conflict::Replace
            )
            .err()
            .unwrap()
            .contains("Incomplete extracted file")
        );
        assert_eq!(std::fs::read(dest.join("readme.txt")).unwrap(), b"new data");
    }

    #[test]
    fn corrupt_decode_and_cancellation_leave_existing_file_untouched() {
        let temp = tempfile::tempdir_in("target").unwrap();
        let zip = temp.path().join("broken.zip");
        std::fs::write(&zip, b"not a zip file").unwrap();
        let dest = temp.path().join("output");
        std::fs::create_dir(&dest).unwrap();
        std::fs::write(dest.join("readme.txt"), b"original").unwrap();
        let entries = vec![archive::Entry {
            path: "readme.txt".into(),
            size: 12,
            ..Default::default()
        }];
        let err = run(&zip, &dest, &[], "", &entries, Conflict::Replace)
            .err()
            .unwrap();
        assert!(err.contains("temporary files were removed"));
        let control = progress::Control::new("Extracting", 12, 1);
        control.cancel.cancel();
        assert!(
            progress::run(control, || run(
                &zip,
                &dest,
                &[],
                "",
                &entries,
                Conflict::Replace
            ))
            .is_err()
        );
        assert_eq!(std::fs::read(dest.join("readme.txt")).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
    }

    fn zip_with(path: &Path, name: &str, data: &[u8], method: zip::CompressionMethod) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        w.start_file(
            name.to_string(),
            zip::write::SimpleFileOptions::default().compression_method(method),
        )
        .unwrap();
        io::Write::write_all(&mut w, data).unwrap();
        w.finish().unwrap();
    }

    fn run_all(archive_path: &Path, dest: &Path) -> Result<Report, String> {
        let entries = archive::list(archive_path, "").unwrap();
        let control = progress::Control::new("Extracting", 0, 1);
        progress::run(control, || {
            run(archive_path, dest, &[], "", &entries, Conflict::Replace)
        })
    }

    #[test]
    fn expansion_bomb_is_stopped_and_can_be_allowed_once() {
        let dir = tempfile::tempdir().unwrap();
        let bomb = dir.path().join("bomb.zip");
        // 24 MB of zeros stored as a few KB of bzip2: a ratio far above 1000:1.
        zip_with(
            &bomb,
            "zeros.bin",
            &vec![0u8; 24 * 1024 * 1024],
            zip::CompressionMethod::Bzip2,
        );
        let packed = std::fs::metadata(&bomb).unwrap().len();
        assert!(
            24 * 1024 * 1024 / packed > progress::DEFAULT_RATIO,
            "test archive is a real bomb ({packed} bytes)"
        );
        let out = dir.path().join("out");
        let err = run_all(&bomb, &out)
            .err()
            .expect("the bomb must be stopped");
        assert!(
            err.contains(progress::LIMIT_MARK) && err.contains("zeros.bin"),
            "{err}"
        );
        assert!(
            out.read_dir().unwrap().next().is_none(),
            "nothing half-written is left in the destination"
        );
        // "Allow once" lets the same archive through; afterwards the limit is back.
        progress::allow_once();
        let ok = run_all(&bomb, &out);
        progress::clear_allow_once();
        assert_eq!(ok.unwrap().written, 1);
        assert!(run_all(&bomb, &dir.path().join("again")).is_err());
    }

    #[test]
    fn output_far_beyond_the_reported_size_is_stopped() {
        assert!(progress::check_expansion("f.bin", 1000, 1050, None).is_ok());
        assert!(
            progress::check_expansion("f.bin", 10_000_000, 11_000_000, None).is_ok(),
            "exactly 10% over is fine"
        );
        let e = progress::check_expansion("f.bin", 10_000_000, 11_500_000, None)
            .unwrap_err()
            .to_string();
        assert!(e.contains(progress::LIMIT_MARK), "{e}");
        assert!(
            progress::check_expansion("f.bin", 0, 50_000_000, None).is_ok(),
            "unknown sizes are left to the ratio check"
        );
        assert!(progress::check_expansion("f.bin", 0, 50_000_000, Some(10_000)).is_err());
        assert!(
            progress::check_expansion("small.bin", 0, 1_000_000, Some(100)).is_ok(),
            "tiny files are never flagged"
        );
    }

    #[test]
    fn preview_refuses_files_larger_than_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("big.zip");
        zip_with(
            &p,
            "big.txt",
            &vec![b'a'; 3 * 1024 * 1024],
            zip::CompressionMethod::Deflated,
        );
        let err = archive::read_entry_capped(&p, "big.txt", "", 1024 * 1024).unwrap_err();
        assert!(err.contains("too large to preview"), "{err}");
        assert_eq!(
            archive::read_entry_capped(&p, "big.txt", "", 4 * 1024 * 1024)
                .unwrap()
                .len(),
            3 * 1024 * 1024
        );
        assert_eq!(archive::MAX_PREVIEW_TEXT, 20 * 1024 * 1024);
        assert_eq!(archive::MAX_PREVIEW_IMAGE, 50 * 1024 * 1024);
    }

    #[cfg(windows)]
    #[test]
    fn zone_identifier_is_copied_to_extracted_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloaded.zip");
        zip_with(
            &p,
            "inside/a.txt",
            b"hello",
            zip::CompressionMethod::Deflated,
        );
        let zone = b"[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://example.test/\r\n";
        std::fs::write(zone_stream(&p), zone).unwrap();
        let out = dir.path().join("out");
        run_all(&p, &out).unwrap();
        assert_eq!(
            std::fs::read(zone_stream(&out.join("inside/a.txt"))).unwrap(),
            zone
        );
        // Files opened by double-click get the same mark.
        let opened = dir.path().join("opened.txt");
        std::fs::write(&opened, b"x").unwrap();
        copy_zone(&p, &opened);
        assert_eq!(std::fs::read(zone_stream(&opened)).unwrap(), zone);
        // An archive that was not downloaded leaves files unmarked, and the setting can turn it off.
        let local = dir.path().join("local.zip");
        zip_with(&local, "b.txt", b"hi", zip::CompressionMethod::Deflated);
        run_all(&local, &dir.path().join("out2")).unwrap();
        assert!(std::fs::read(zone_stream(&dir.path().join("out2/b.txt"))).is_err());
        set_motw(false);
        run_all(&p, &dir.path().join("out3")).unwrap();
        set_motw(true);
        assert!(std::fs::read(zone_stream(&dir.path().join("out3/inside/a.txt"))).is_err());
    }
    fn entry(path: &str, is_dir: bool) -> archive::Entry {
        archive::Entry {
            path: path.into(),
            is_dir,
            size: if is_dir { 0 } else { 10 },
            ..Default::default()
        }
    }

    #[test]
    fn smart_extract_never_doubles_the_folder() {
        let dest = Path::new("D:/out");
        let a = Path::new("C:/dl/photos.zip");
        // One top folder (with or without its own entry): straight into the destination.
        let single = [
            entry("photos", true),
            entry("photos/a.jpg", false),
            entry("photos/sub/b.jpg", false),
        ];
        assert_eq!(smart_destination(a, &single, &[], dest), dest);
        assert_eq!(
            smart_destination(a, &single[1..], &[], dest),
            dest,
            "folder entry missing from the list"
        );
        // Loose files, or several top-level items: a folder named after the archive.
        let loose = [entry("a.jpg", false), entry("b.jpg", false)];
        assert_eq!(smart_destination(a, &loose, &[], dest), dest.join("photos"));
        let mixed = [entry("one/x.txt", false), entry("two/y.txt", false)];
        assert_eq!(smart_destination(a, &mixed, &[], dest), dest.join("photos"));
        let file_and_folder = [entry("readme.txt", false), entry("src/a.rs", false)];
        assert_eq!(
            smart_destination(a, &file_and_folder, &[], dest),
            dest.join("photos")
        );
        // A single loose file is not a folder.
        assert_eq!(
            smart_destination(a, &[entry("only.txt", false)], &[], dest),
            dest.join("photos")
        );
        // Choosing items inside the one folder keeps them straight in; choosing across folders does not.
        assert_eq!(
            smart_destination(a, &mixed, &["one/x.txt".to_string()], dest),
            dest
        );
        assert_eq!(
            smart_destination(Path::new("data.tar.gz"), &loose, &[], dest),
            dest.join("data")
        );
        assert_eq!(smart_destination(a, &[], &[], dest), dest.join("photos"));
    }

    fn make_zip(path: &Path, files: &[(&str, &str)], pw: &str) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (n, d) in files {
            let mut o = zip::write::SimpleFileOptions::default();
            if !pw.is_empty() {
                o = o.with_aes_encryption(zip::AesMode::Aes256, pw);
            }
            w.start_file(n.to_string(), o).unwrap();
            io::Write::write_all(&mut w, d.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn batch_extracts_each_archive_to_its_own_folder_and_reports_each_result() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        make_zip(
            &d.join("folder.zip"),
            &[("folder/a.txt", "A"), ("folder/b.txt", "B")],
            "",
        );
        make_zip(&d.join("loose.zip"), &[("x.txt", "X"), ("y.txt", "Y")], "");
        make_zip(&d.join("locked.zip"), &[("s.txt", "secret")], "pw");
        std::fs::write(d.join("broken.zip"), b"this is not a zip").unwrap();
        let archives: Vec<PathBuf> = ["folder.zip", "loose.zip", "locked.zip", "broken.zip"]
            .iter()
            .map(|n| d.join(n))
            .collect();
        let control = progress::Control::new("Extracting", 0, archives.len());
        let items = progress::run(control.clone(), || batch(&archives, None, true, &[]));
        assert_eq!(items.len(), 4);
        assert!(
            matches!(items[0].outcome, Outcome::Done { files: 2, .. }),
            "{:?}",
            items[0].outcome
        );
        assert!(matches!(items[1].outcome, Outcome::Done { files: 2, .. }));
        assert_eq!(items[2].outcome, Outcome::PasswordNeeded);
        assert!(
            matches!(items[3].outcome, Outcome::Failed(_)),
            "{:?}",
            items[3].outcome
        );
        assert_eq!(
            control.snapshot().finished,
            4,
            "one progress step per archive"
        );
        // Smart: the single top folder is not doubled; loose files get a folder named after the archive.
        assert_eq!(
            std::fs::read_to_string(d.join("folder/a.txt")).unwrap(),
            "A"
        );
        assert!(!d.join("folder/folder").exists());
        assert_eq!(std::fs::read_to_string(d.join("loose/y.txt")).unwrap(), "Y");
        assert!(
            !d.join("locked").exists(),
            "nothing is left from the protected archive"
        );
        let text = summary(&items);
        assert!(
            text.starts_with("2 extracted OK, 1 need a password, 1 failed"),
            "{text}"
        );
        assert!(
            text.contains("Password needed: locked.zip") && text.contains("Failed: broken.zip"),
            "{text}"
        );
        // With the password available, the protected archive is opened too — into one chosen folder.
        let into = d.join("all");
        let again = batch(
            &archives[2..3],
            Some(&into),
            false,
            &["nope".into(), "pw".into()],
        );
        assert!(
            matches!(again[0].outcome, Outcome::Done { files: 1, .. }),
            "{:?}",
            again[0].outcome
        );
        assert_eq!(
            std::fs::read_to_string(into.join("locked/s.txt")).unwrap(),
            "secret"
        );
        // Cancelling stops the rest without panicking.
        let c2 = progress::Control::new("Extracting", 0, 2);
        c2.cancel.cancel();
        let cancelled = progress::run(c2, || {
            batch(&archives[..2], Some(&d.join("never")), true, &[])
        });
        assert!(
            cancelled
                .iter()
                .all(|i| matches!(i.outcome, Outcome::Failed(_)))
        );
    }
    #[test]
    fn windows_device_names_are_refused_in_every_spelling() {
        for name in [
            "CON",
            "con",
            "PRN",
            "AUX",
            "NUL",
            "NUL.txt",
            "aux.tar.gz",
            "COM1",
            "com9.log",
            "LPT1",
            "lpt9",
            "COM0",
            "LPT0",
            "COM0.txt",
            "CONIN$",
            "conout$",
            "CONIN$.txt",
            "COM¹",
            "COM²",
            "COM³",
            "LPT¹",
            "LPT²",
            "LPT³",
            "lpt³.txt",
            "COM1 ",
        ] {
            assert!(is_reserved_windows_name(name), "{name} must be refused");
        }
        for name in [
            "CONSOLE",
            "COM",
            "COM10",
            "COMM1",
            "LPT",
            "PORT1",
            "CONIN",
            "CONOUT",
            "NULL",
            "AUXILIARY",
            "readme.txt",
            "com1x",
            "x.CON",
            "",
        ] {
            assert!(
                !is_reserved_windows_name(name),
                "{name} is an ordinary name"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn extraction_paths_with_device_names_are_unsafe_on_windows() {
        for bad in [
            "folder/CONIN$",
            "CONOUT$.txt",
            "a/COM0",
            "LPT0/x.txt",
            "dir/COM¹.bin",
            "LPT³",
        ] {
            assert!(relative(bad).is_err(), "{bad}");
        }
        assert!(relative("folder/COM10.txt").is_ok());
    }
}
