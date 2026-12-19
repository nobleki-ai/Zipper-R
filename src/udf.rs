use crate::archive::{Entry, fmt_epoch, matches, safe_rel};
use crate::progress;
use hadris_fs::sync::Volume;
use hadris_fs::{MountOptions, OpenOptions};
use hadris_storage::host::FileDevice;
use hadris_udf::sync::UdfFs;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

type Disc = Volume<UdfFs<FileDevice>>;

pub fn detected(path: &Path) -> Result<bool, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    // UDF volume recognition follows any ISO9660 descriptors on a bridge disc.
    for sector in 16..64 {
        let offset = sector * 2048;
        if offset + 7 > len {
            break;
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        let mut header = [0; 7];
        file.read_exact(&mut header).map_err(|e| e.to_string())?;
        if &header[1..6] == b"NSR02" || &header[1..6] == b"NSR03" {
            return Ok(true);
        }
    }
    Ok(false)
}

fn open(path: &Path) -> Result<Disc, String> {
    let device = FileDevice::open(path).map_err(|e| e.to_string())?;
    let fs = UdfFs::mount(device, MountOptions::new())
        .map_err(|e| format!("Could not read the UDF filesystem: {e}"))?;
    Ok(Volume::new(fs))
}

fn entries(disc: &Disc) -> Result<Vec<Entry>, String> {
    let mut pending = vec![(String::from("/"), 0)];
    let mut entries = Vec::new();
    while let Some((dir, depth)) = pending.pop() {
        progress::check().map_err(|e| e.to_string())?;
        if depth > 256 {
            return Err("UDF directory nesting exceeds the safety limit".into());
        }
        for entry in disc.read_dir(dir.as_bytes()).map_err(|e| e.to_string())? {
            progress::check().map_err(|e| e.to_string())?;
            let entry = entry.map_err(|e| e.to_string())?;
            if !entry.file_type().is_dir() && !entry.file_type().is_file() {
                continue;
            }
            let name = std::str::from_utf8(entry.name().as_bytes())
                .map_err(|e| format!("Invalid UDF filename: {e}"))?;
            if name == "." || name == ".." {
                continue;
            }
            let path = format!("{}/{}", dir.trim_end_matches('/'), name);
            let meta = disc
                .metadata(path.as_bytes())
                .map_err(|e| format!("{path}: {e}"))?;
            let is_dir = meta.file_type().is_dir();
            if !is_dir && !meta.file_type().is_file() {
                continue;
            }
            if is_dir {
                pending.push((path.clone(), depth + 1));
            }
            if entries.len() % 250 == 0 {
                progress::note(&format!(
                    "Reading the disc's file list… {} items so far",
                    entries.len()
                ));
            }
            entries.push(Entry {
                path: path.trim_start_matches('/').into(),
                size: if is_dir { 0 } else { meta.len() },
                modified: meta
                    .modified()
                    .map(|t| fmt_epoch(t.unix_seconds().max(0) as u64))
                    .unwrap_or_default(),
                is_dir,
                ..Default::default()
            });
        }
    }
    Ok(entries)
}

pub fn list(path: &Path) -> Result<Vec<Entry>, String> {
    entries(&open(path)?)
}

pub fn extract(
    path: &Path,
    dest: &Path,
    selected: &[String],
    test_only: bool,
) -> Result<(), String> {
    let disc = open(path)?;
    for entry in entries(&disc)? {
        progress::check().map_err(|e| e.to_string())?;
        if !selected.is_empty() && !matches(&entry.path, selected) {
            continue;
        }
        let rel =
            safe_rel(&entry.path).ok_or_else(|| format!("Unsafe UDF filename: {}", entry.path))?;
        let out = dest.join(rel);
        if entry.is_dir {
            if !test_only {
                std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
            }
            continue;
        }
        let mut input = disc
            .open(
                format!("/{}", entry.path).as_bytes(),
                OpenOptions::new().read(),
            )
            .map_err(|e| e.to_string())?;
        let copied = if test_only {
            progress::copy(&entry.path, entry.size, &mut input, std::io::sink())
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            progress::copy(
                &entry.path,
                entry.size,
                &mut input,
                File::create(out).map_err(|e| e.to_string())?,
            )
        }
        .map_err(|e| e.to_string())?;
        if copied != entry.size {
            return Err(format!(
                "Incomplete UDF file: {} (read {copied} of {} bytes)",
                entry.path, entry.size
            ));
        }
    }
    Ok(())
}
