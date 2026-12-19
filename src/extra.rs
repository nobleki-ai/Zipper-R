//! Extra read-only formats, all through free pure-Rust libraries:
//! ISO 9660 / Joliet / Rock Ridge (`cdfs`), UDF (`hadris-udf`) and cpio, ar (.a/.deb), CAB, LHA/LZH and
//! StuffIt (`atlas-archive`).
use crate::archive::{Entry, Kind, fmt_epoch, matches, norm, safe_rel};
use crate::progress;
use atlas_archive::{Data, Kind as AKind, Limits, ar, cab::Cab, cpio, lha::Lha, sit::Sit};
use atlas_fs_core::io::block::BlockSource;
use atlas_fs_core::io::file::FileSource;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

fn es<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn list(k: Kind, p: &Path) -> Result<Vec<Entry>, String> {
    if k == Kind::Iso {
        return iso_list(p);
    }
    let src = FileSource::open(p).map_err(es)?;
    let lim = Limits::default();
    let entries: Vec<atlas_archive::Entry> = match k {
        Kind::Cpio => cpio::list(&src, &lim).map_err(es)?,
        Kind::Ar => ar::list(&src, &lim).map_err(es)?,
        Kind::Cab => Cab::parse(&src, &lim).map_err(es)?.entries().to_vec(),
        Kind::Lha => Lha::parse(&src, &lim).map_err(es)?.entries().to_vec(),
        Kind::Sit => Sit::parse(&src, &lim).map_err(es)?.entries().to_vec(),
        _ => return Err("Unsupported format".into()),
    };
    Ok(entries
        .iter()
        .filter(|e| matches!(e.kind, AKind::File | AKind::Dir))
        .map(|e| Entry {
            path: norm(&e.path),
            size: if e.kind == AKind::Dir { 0 } else { e.size },
            modified: e
                .mtime
                .map(|t| fmt_epoch(t.max(0) as u64))
                .unwrap_or_default(),
            is_dir: e.kind == AKind::Dir,
            ..Default::default()
        })
        .collect())
}

/// Extracts (or, with `test_only`, just decodes) everything or the chosen paths.
pub fn extract(
    k: Kind,
    p: &Path,
    dest: &Path,
    sel: &[String],
    test_only: bool,
) -> Result<(), String> {
    if k == Kind::Iso {
        return iso_extract(p, dest, sel, test_only);
    }
    let src = FileSource::open(p).map_err(es)?;
    let lim = Limits::default();
    let all = sel.is_empty();
    let entries: Vec<atlas_archive::Entry>;
    let mut cab: Option<Cab> = None;
    let mut lha: Option<Lha> = None;
    let mut sit: Option<Sit> = None;
    match k {
        Kind::Cpio => entries = cpio::list(&src, &lim).map_err(es)?,
        Kind::Ar => entries = ar::list(&src, &lim).map_err(es)?,
        Kind::Cab => {
            let c = Cab::parse(&src, &lim).map_err(es)?;
            entries = c.entries().to_vec();
            cab = Some(c);
        }
        Kind::Lha => {
            let l = Lha::parse(&src, &lim).map_err(es)?;
            entries = l.entries().to_vec();
            lha = Some(l);
        }
        Kind::Sit => {
            let s = Sit::parse(&src, &lim).map_err(es)?;
            entries = s.entries().to_vec();
            sit = Some(s);
        }
        _ => return Err("Unsupported format".into()),
    }
    let mut folder_cache: Option<(u32, Vec<u8>)> = None;
    for e in &entries {
        progress::check().map_err(es)?;
        if !matches!(e.kind, AKind::File | AKind::Dir) {
            continue;
        }
        let name = norm(&e.path);
        if !all && !matches(&name, sel) {
            continue;
        }
        if e.kind == AKind::Dir {
            if !test_only && let Some(rel) = safe_rel(&name) {
                std::fs::create_dir_all(dest.join(rel)).map_err(es)?;
            }
            continue;
        }
        let mut out: Box<dyn Write> = if test_only {
            Box::new(std::io::sink())
        } else {
            let Some(rel) = safe_rel(&name) else { continue };
            let path = dest.join(rel);
            if let Some(par) = path.parent() {
                std::fs::create_dir_all(par).map_err(es)?;
            }
            Box::new(File::create(&path).map_err(es)?)
        };
        out = Box::new(progress::TrackedWriter::new(out, &name, e.size));
        match e.data {
            Data::Stored { offset } => {
                let mut pos = 0u64;
                let mut buf = vec![0u8; 1 << 20];
                while pos < e.size {
                    let n = (e.size - pos).min(buf.len() as u64) as usize;
                    src.read_at(offset + pos, &mut buf[..n]).map_err(es)?;
                    out.write_all(&buf[..n]).map_err(es)?;
                    pos += n as u64;
                }
            }
            Data::Folder { folder, offset } => {
                let Some(c) = &cab else { continue };
                if folder_cache.as_ref().map(|f| f.0) != Some(folder) {
                    let mut v = Vec::new();
                    c.decode_folder(
                        &src,
                        folder as usize,
                        &mut progress::CancellableWriter(&mut v),
                        &lim,
                    )
                    .map_err(es)?;
                    folder_cache = Some((folder, v));
                }
                let data = &folder_cache.as_ref().unwrap().1;
                let (a, b) = (offset as usize, (offset + e.size) as usize);
                if b > data.len() {
                    return Err("The cabinet is damaged".into());
                }
                out.write_all(&data[a..b]).map_err(es)?;
            }
            Data::Member { index } => {
                if let Some(l) = &lha {
                    l.extract(&src, index as usize, &mut out).map_err(es)?;
                } else if let Some(s) = &sit {
                    s.extract(&src, index as usize, &mut out, &lim)
                        .map_err(es)?;
                }
            }
            Data::None | Data::Missing => {}
        }
        out.flush().map_err(es)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ ISO 9660

fn clean_iso_name(s: &str) -> String {
    let s = s.split(';').next().unwrap_or(s);
    s.trim_end_matches('.').to_string()
}

#[allow(clippy::type_complexity)]
fn iso_visit<T: cdfs::ISO9660Reader>(
    dir: &cdfs::ISODirectory<T>,
    prefix: &str,
    f: &mut dyn FnMut(&str, &cdfs::DirectoryEntry<T>) -> Result<(), String>,
) -> Result<(), String> {
    for e in dir.contents() {
        let e = e.map_err(|e| format!("{e:?}"))?;
        let id = e.identifier().to_string();
        if id == "." || id == ".." || id.is_empty() || id == "\u{0}" || id == "\u{1}" {
            continue;
        }
        let path = format!("{prefix}{}", clean_iso_name(&id));
        match &e {
            cdfs::DirectoryEntry::Directory(d) => {
                f(&path, &e)?;
                iso_visit(d, &format!("{path}/"), f)?;
            }
            cdfs::DirectoryEntry::File(_) => f(&path, &e)?,
            cdfs::DirectoryEntry::Symlink(_) => {}
        }
    }
    Ok(())
}

fn iso_list(p: &Path) -> Result<Vec<Entry>, String> {
    if crate::udf::detected(p)? {
        return crate::udf::list(p);
    }
    use cdfs::ExtraAttributes;
    let iso = cdfs::ISO9660::new(File::open(p).map_err(es)?).map_err(|e| format!("{e:?}"))?;
    let mut v = vec![];
    iso_visit(iso.root(), "", &mut |path, e| {
        let (size, is_dir) = match e {
            cdfs::DirectoryEntry::File(f) => (f.size() as u64, false),
            _ => (0, true),
        };
        progress::check().map_err(es)?;
        if v.len() % 250 == 0 {
            progress::note(&format!(
                "Reading the disc's file list… {} items so far",
                v.len()
            ));
        }
        v.push(Entry {
            path: norm(path),
            size,
            modified: fmt_epoch(e.time().unix_timestamp().max(0) as u64),
            is_dir,
            ..Default::default()
        });
        Ok(())
    })?;
    Ok(v)
}

fn iso_extract(p: &Path, dest: &Path, sel: &[String], test_only: bool) -> Result<(), String> {
    if crate::udf::detected(p)? {
        return crate::udf::extract(p, dest, sel, test_only);
    }
    let iso = cdfs::ISO9660::new(File::open(p).map_err(es)?).map_err(|e| format!("{e:?}"))?;
    let all = sel.is_empty();
    iso_visit(iso.root(), "", &mut |path, e| {
        let name = norm(path);
        if !all && !matches(&name, sel) {
            return Ok(());
        }
        match e {
            cdfs::DirectoryEntry::Directory(_) => {
                if !test_only && let Some(rel) = safe_rel(&name) {
                    std::fs::create_dir_all(dest.join(rel)).map_err(es)?;
                }
            }
            cdfs::DirectoryEntry::File(f) => {
                let mut out: Box<dyn Write> = if test_only {
                    Box::new(std::io::sink())
                } else {
                    let Some(rel) = safe_rel(&name) else {
                        return Ok(());
                    };
                    let path = dest.join(rel);
                    if let Some(par) = path.parent() {
                        std::fs::create_dir_all(par).map_err(es)?;
                    }
                    Box::new(File::create(&path).map_err(es)?)
                };
                out = Box::new(progress::TrackedWriter::new(out, &name, f.size() as u64));
                let mut r = f.read();
                let mut buf = vec![0u8; 1 << 20];
                loop {
                    let n = r.read(&mut buf).map_err(es)?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n]).map_err(es)?;
                }
                out.flush().map_err(es)?;
            }
            _ => {}
        }
        Ok(())
    })
}
