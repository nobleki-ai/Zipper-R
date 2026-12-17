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

pub struct Report {
    pub destination: PathBuf,
    pub written: usize,
    pub skipped: usize,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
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
        let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        if name.ends_with([' ', '.'])
            || name.contains(['<', '>', '"', '|', '?', '*'])
            || name.chars().any(|c| c < ' ')
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(stem.as_bytes().get(3), Some(b'1'..=b'9'))
                && stem.len() == 4)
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
        if let Some(meta) = metadata(&path)? {
            if linked(&meta) {
                return Err(format!(
                    "Extraction through a link is not allowed: {}",
                    path.display()
                ));
            }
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
                } else if publish_file(stage.path().join(&rel), &target, policy)? {
                    written += 1;
                } else {
                    skipped += 1;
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
                "{written} complete file(s) saved; {skipped} skipped. Existing replacements already completed are kept; this is not a full rollback."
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
}
