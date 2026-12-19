//! Fast editing of 7z and TAR archives: the old archive is read entry by entry and every
//! unchanged entry is streamed straight into the new one — nothing is unpacked to a scratch folder.
//! Timestamps, permissions and per-file attributes travel with each entry.
//!
//! (ZIP is edited by copying its compressed data untouched, see `rewrite_zip` in archive.rs.)

use crate::archive::{self, Kind, OutFmt, matches, norm};
use crate::progress;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// A file or folder to put into the archive under `name`.
#[derive(Clone, Debug)]
pub struct AddItem {
    pub name: String,
    pub abs: PathBuf,
    pub is_dir: bool,
}

/// What to change. Everything else is carried over as it is.
#[derive(Default, Clone)]
pub struct Edit {
    /// Entries (or whole folders) to leave out.
    pub delete: Vec<String>,
    /// Rename an entry or folder: (old, new).
    pub rename: Option<(String, String)>,
    /// New files and folders; an existing file with the same name is replaced.
    pub add: Vec<AddItem>,
    /// New empty folders (kept only when they don't exist yet).
    pub make_dirs: Vec<String>,
}

impl Edit {
    fn replaces(&self, name: &str) -> bool {
        self.add.iter().any(|a| !a.is_dir && a.name == name)
    }

    fn renamed(&self, name: &str) -> String {
        match &self.rename {
            Some((old, new)) if matches(name, std::slice::from_ref(old)) => {
                format!("{new}{}", &name[old.len()..])
            }
            _ => name.to_string(),
        }
    }
}

/// Formats that can be edited this way.
pub fn supported(k: Kind) -> bool {
    k == Kind::SevenZ || k.is_tar()
}

fn io(e: impl ToString) -> String {
    e.to_string()
}

/// Rewrites `p` with `edit` applied, replacing it only when everything succeeded.
pub fn apply(p: &Path, pw: &str, edit: &Edit) -> Result<(), String> {
    let k = archive::kind(p);
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let tmp = p.with_file_name(format!("{name}.zipper-tmp"));
    progress::check().map_err(io)?;
    progress::phase("Rewriting archive", 0, 0);
    let result = if k == Kind::SevenZ {
        sevenz(p, &tmp, pw, edit)
    } else {
        tar(p, &tmp, k, edit)
    };
    match result.and_then(|_| progress::check().map_err(io)) {
        Ok(()) => archive::replace_file(&tmp, p).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- TAR

fn tar_header_for(meta: &std::fs::Metadata) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_metadata(meta);
    h
}

fn tar_copy<W: Write>(
    input: Box<dyn Read>,
    b: &mut tar::Builder<W>,
    e: &Edit,
) -> std::io::Result<()> {
    let mut a = tar::Archive::new(input);
    let mut have_dirs: HashSet<String> = HashSet::new();
    for entry in a.entries()? {
        progress::check()?;
        let mut entry = entry?;
        let name = norm(&entry.path()?.to_string_lossy());
        if name.is_empty() || name == "." {
            continue;
        }
        if matches(&name, &e.delete) || e.replaces(&name) {
            continue;
        }
        let new_name = e.renamed(&name);
        let mut header = entry.header().clone();
        let ty = header.entry_type();
        if ty.is_symlink() || ty.is_hard_link() {
            if let Some(link) = entry.link_name()?.map(|l| l.into_owned()) {
                b.append_link(&mut header, &new_name, link)?;
            }
            continue;
        }
        if ty.is_dir() {
            have_dirs.insert(new_name.clone());
            b.append_data(&mut header, format!("{new_name}/"), std::io::empty())?;
            continue;
        }
        progress::start_file(&name, header.size().unwrap_or(0));
        b.append_data(&mut header, &new_name, progress::FileReader(&mut entry))?;
        progress::finish_file();
    }
    for item in &e.add {
        progress::check()?;
        if item.is_dir {
            if have_dirs.insert(item.name.clone()) {
                b.append_dir(&item.name, &item.abs)?;
            }
        } else {
            let file = File::open(&item.abs)?;
            let mut header = tar_header_for(&file.metadata()?);
            progress::start_file(&item.name, header.size().unwrap_or(0));
            b.append_data(&mut header, &item.name, progress::FileReader(file))?;
            progress::finish_file();
        }
    }
    for dir in &e.make_dirs {
        if have_dirs.insert(dir.clone()) {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Directory);
            h.set_mode(0o755);
            h.set_size(0);
            h.set_mtime(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            );
            b.append_data(&mut h, format!("{dir}/"), std::io::empty())?;
        }
    }
    Ok(())
}

fn tar_write<W: Write>(w: W, input: Box<dyn Read>, e: &Edit) -> Result<W, String> {
    let mut b = tar::Builder::new(w);
    tar_copy(input, &mut b, e).map_err(io)?;
    b.into_inner().map_err(io)
}

fn tar(p: &Path, tmp: &Path, k: Kind, e: &Edit) -> Result<(), String> {
    let input = k
        .stream(File::open(p).map_err(io)?)
        .ok_or("Could not open this archive")?;
    let out = || {
        File::create(tmp)
            .map(progress::CancellableWriter)
            .map_err(io)
    };
    match archive::out_fmt_of(k) {
        Some(OutFmt::Tar) => {
            tar_write(out()?, input, e)?;
        }
        Some(OutFmt::TarGz) => {
            tar_write(
                flate2::write::GzEncoder::new(out()?, flate2::Compression::default()),
                input,
                e,
            )?
            .finish()
            .map_err(io)?;
        }
        Some(OutFmt::TarBz2) => {
            tar_write(
                bzip2::write::BzEncoder::new(out()?, bzip2::Compression::default()),
                input,
                e,
            )?
            .finish()
            .map_err(io)?;
        }
        Some(OutFmt::TarXz) => {
            tar_write(liblzma::write::XzEncoder::new(out()?, 6), input, e)?
                .finish()
                .map_err(io)?;
        }
        Some(OutFmt::TarZst) => {
            tar_write(
                zstd::stream::write::Encoder::new(out()?, 3).map_err(io)?,
                input,
                e,
            )?
            .finish()
            .map_err(io)?;
        }
        Some(OutFmt::TarLz4) => {
            tar_write(lz4_flex::frame::FrameEncoder::new(out()?), input, e)?
                .finish()
                .map_err(io)?;
        }
        _ => return Err("Editing isn't supported for this format".into()),
    }
    Ok(())
}

// ---------------------------------------------------------------- 7z

fn sevenz(p: &Path, tmp: &Path, pw: &str, e: &Edit) -> Result<(), String> {
    use sevenz_rust2::{
        ArchiveEntry, ArchiveReader, ArchiveWriter, EncoderConfiguration, Password,
        encoder_options as eo,
    };
    // Names readable without the password = the file names were not encrypted.
    let names_encrypted = !pw.is_empty() && sevenz_rust2::Archive::open(p).is_err();
    let mut r = ArchiveReader::open(p, Password::from(pw)).map_err(io)?;
    let mut w = ArchiveWriter::new(progress::CancellableWriter(File::create(tmp).map_err(io)?))
        .map_err(io)?;
    let mut methods: Vec<EncoderConfiguration> = vec![];
    if !pw.is_empty() {
        methods.push(eo::AesEncoderOptions::new(pw.into()).into());
    }
    methods.push(eo::Lzma2Options::from_level(5).into());
    w.set_content_methods(methods);
    w.set_encrypt_header(names_encrypted);
    let mut have_dirs: HashSet<String> = HashSet::new();
    r.for_each_entries(|entry, reader| {
        progress::check()?;
        let name = norm(entry.name());
        if matches(&name, &e.delete) || e.replaces(&name) {
            // A solid block must still be read through to reach the entries after this one.
            progress::copy_untracked(reader, &mut std::io::sink())?;
            return Ok(true);
        }
        let mut copy = entry.clone();
        copy.name = e.renamed(&name);
        if entry.is_directory() {
            have_dirs.insert(copy.name.clone());
            w.push_archive_entry::<&[u8]>(copy, None)?;
        } else {
            progress::start_file(&name, entry.size());
            w.push_archive_entry(copy, Some(progress::FileReader(reader)))?;
            progress::finish_file();
        }
        Ok(true)
    })
    .map_err(io)?;
    for item in &e.add {
        progress::check().map_err(io)?;
        let entry = ArchiveEntry::from_path(&item.abs, item.name.clone());
        if item.is_dir {
            if have_dirs.insert(item.name.clone()) {
                w.push_archive_entry::<&[u8]>(entry, None).map_err(io)?;
            }
        } else {
            let file = File::open(&item.abs).map_err(io)?;
            progress::start_file(&item.name, file.metadata().map_err(io)?.len());
            w.push_archive_entry(entry, Some(progress::FileReader(file)))
                .map_err(io)?;
            progress::finish_file();
        }
    }
    for dir in &e.make_dirs {
        if have_dirs.insert(dir.clone()) {
            w.push_archive_entry::<&[u8]>(ArchiveEntry::new_directory(dir), None)
                .map_err(io)?;
        }
    }
    w.finish().map(|_| ()).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{CreateSpec, create, expand_sources, extract, find_leftovers, list};

    const MTIME: u64 = 1_000_000_000; // 2001-09-09

    /// A tar.* written by hand so that modes, owners and times are known exactly.
    fn handmade_tar(path: &Path, fmt: OutFmt) {
        let file = File::create(path).unwrap();
        let put = |b: &mut tar::Builder<Box<dyn Write>>| {
            for (name, data, mode, uid) in [
                ("keep/a.txt", &b"alpha"[..], 0o750u32, 1234u64),
                ("keep/b.sh", b"#!/bin/sh\n", 0o755, 0),
                ("gone.txt", b"bye", 0o600, 7),
                ("old/x.txt", b"x", 0o644, 0),
            ] {
                let mut h = tar::Header::new_gnu();
                h.set_size(data.len() as u64);
                h.set_mode(mode);
                h.set_uid(uid);
                h.set_mtime(MTIME);
                b.append_data(&mut h, name, data).unwrap();
            }
            let mut d = tar::Header::new_gnu();
            d.set_entry_type(tar::EntryType::Directory);
            d.set_mode(0o700);
            d.set_mtime(MTIME);
            d.set_size(0);
            b.append_data(&mut d, "keep/", std::io::empty()).unwrap();
            let mut l = tar::Header::new_gnu();
            l.set_entry_type(tar::EntryType::Symlink);
            l.set_mtime(MTIME);
            l.set_size(0);
            b.append_link(&mut l, "keep/link", "a.txt").unwrap();
        };
        let w: Box<dyn Write> = match fmt {
            OutFmt::TarGz => Box::new(flate2::write::GzEncoder::new(
                file,
                flate2::Compression::fast(),
            )),
            OutFmt::TarXz => Box::new(liblzma::write::XzEncoder::new(file, 1)),
            OutFmt::TarZst => Box::new(
                zstd::stream::write::Encoder::new(file, 1)
                    .unwrap()
                    .auto_finish(),
            ),
            _ => Box::new(file),
        };
        let mut b = tar::Builder::new(w);
        put(&mut b);
        b.finish().unwrap();
        drop(b);
    }

    fn tar_headers(path: &Path) -> Vec<(String, u32, u64, u64, tar::EntryType, Option<String>)> {
        let k = archive::kind(path);
        let mut a = tar::Archive::new(k.stream(File::open(path).unwrap()).unwrap());
        a.entries()
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let h = e.header();
                (
                    norm(&e.path().unwrap().to_string_lossy()),
                    h.mode().unwrap_or(0),
                    h.mtime().unwrap_or(0),
                    h.uid().unwrap_or(0),
                    h.entry_type(),
                    e.link_name()
                        .unwrap()
                        .map(|l| l.to_string_lossy().to_string()),
                )
            })
            .collect()
    }

    #[test]
    fn tar_edits_stream_entries_and_keep_modes_owners_times_and_links() {
        let dir = tempfile::tempdir().unwrap();
        let extra = dir.path().join("new.txt");
        std::fs::write(&extra, "brand new").unwrap();
        let folder = dir.path().join("folder");
        std::fs::create_dir_all(folder.join("empty")).unwrap();
        std::fs::write(folder.join("f.txt"), "in folder").unwrap();
        for fmt in [OutFmt::Tar, OutFmt::TarGz, OutFmt::TarXz, OutFmt::TarZst] {
            let p = dir.path().join(format!("t.{}", fmt.ext()));
            handmade_tar(&p, fmt);
            let srcs = expand_sources(&[extra.clone(), folder.clone()]).unwrap();
            let add = srcs
                .iter()
                .map(|s| AddItem {
                    name: format!("keep/{}", s.rel),
                    abs: s.abs.clone(),
                    is_dir: s.is_dir,
                })
                .collect();
            apply(
                &p,
                "",
                &Edit {
                    add,
                    delete: vec!["gone.txt".into()],
                    rename: Some(("old".into(), "older".into())),
                    make_dirs: vec!["fresh".into()],
                },
            )
            .unwrap_or_else(|e| panic!("{}: {e}", fmt.label()));
            let heads = tar_headers(&p);
            let get = |n: &str| {
                heads
                    .iter()
                    .find(|h| h.0 == n)
                    .unwrap_or_else(|| panic!("{} missing {n}: {heads:?}", fmt.label()))
                    .clone()
            };
            assert!(!heads.iter().any(|h| h.0 == "gone.txt"), "deleted");
            assert_eq!(
                get("older/x.txt").1,
                0o644,
                "renamed folder keeps its files"
            );
            assert!(!heads.iter().any(|h| h.0.starts_with("old/")));
            let a = get("keep/a.txt");
            assert_eq!(
                (a.1, a.2, a.3),
                (0o750, MTIME, 1234),
                "{}: mode, time and owner survive",
                fmt.label()
            );
            assert_eq!(get("keep/b.sh").1, 0o755);
            assert_eq!(get("keep").1, 0o700, "folder entry kept");
            let link = get("keep/link");
            assert_eq!(
                (link.4, link.5.as_deref()),
                (tar::EntryType::Symlink, Some("a.txt")),
                "symlink kept"
            );
            assert!(
                heads.iter().any(|h| h.0 == "keep/new.txt")
                    && heads.iter().any(|h| h.0 == "keep/folder/empty")
            );
            assert!(heads.iter().any(|h| h.0 == "fresh" && h.4.is_dir()));
            let out = dir.path().join(format!("o-{}", fmt.ext()));
            // (the symlink is left out: creating links needs special rights on Windows)
            extract(&p, &out, &["keep/new.txt".into(), "keep/a.txt".into()], "").unwrap();
            assert_eq!(
                std::fs::read_to_string(out.join("keep/new.txt")).unwrap(),
                "brand new"
            );
            assert_eq!(
                std::fs::read_to_string(out.join("keep/a.txt")).unwrap(),
                "alpha"
            );
            assert!(find_leftovers(&p, std::time::Duration::ZERO).is_empty());
            // Replacing an entry that already exists keeps one copy, with the new content.
            apply(
                &p,
                "",
                &Edit {
                    add: vec![AddItem {
                        name: "keep/a.txt".into(),
                        abs: extra.clone(),
                        is_dir: false,
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
            let heads = tar_headers(&p);
            assert_eq!(heads.iter().filter(|h| h.0 == "keep/a.txt").count(), 1);
            let out2 = dir.path().join(format!("o2-{}", fmt.ext()));
            extract(&p, &out2, &["keep/a.txt".into()], "").unwrap();
            assert_eq!(
                std::fs::read_to_string(out2.join("keep/a.txt")).unwrap(),
                "brand new"
            );
        }
    }

    fn sevenz_source(dir: &Path) -> (PathBuf, Vec<archive::Src>) {
        let root = dir.join("s");
        std::fs::create_dir_all(root.join("docs/sub")).unwrap();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::write(root.join("docs/a.txt"), "alpha").unwrap();
        std::fs::write(root.join("docs/sub/b.txt"), "beta").unwrap();
        std::fs::write(root.join("c.txt"), "gamma").unwrap();
        for f in ["docs/a.txt", "docs/sub/b.txt", "c.txt"] {
            let file = File::options().write(true).open(root.join(f)).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(MTIME))
                .unwrap();
        }
        (
            root.clone(),
            expand_sources(std::slice::from_ref(&root)).unwrap(),
        )
    }

    fn sz_times(p: &Path, pw: &str) -> Vec<(String, u64)> {
        let a = sevenz_rust2::Archive::open_with_password(p, &sevenz_rust2::Password::from(pw))
            .unwrap();
        a.files
            .iter()
            .filter(|f| f.has_stream())
            .map(|f| {
                (
                    norm(f.name()),
                    std::time::SystemTime::from(f.last_modified_date())
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                )
            })
            .collect()
    }

    #[test]
    fn sevenz_edits_stream_entries_and_keep_timestamps_and_encryption() {
        for (pw, hide_names) in [("", false), ("s3cret", false), ("s3cret", true)] {
            let dir = tempfile::tempdir().unwrap();
            let (_, srcs) = sevenz_source(dir.path());
            let p = dir.path().join("x.7z");
            let mut spec = CreateSpec::new(p.clone(), OutFmt::SevenZ);
            spec.password = pw.into();
            spec.encrypt_names = hide_names;
            create(&spec, &srcs).unwrap();
            let before = fs_bytes(&p);
            let new = dir.path().join("new.txt");
            std::fs::write(&new, "fresh").unwrap();
            // Wrong password: nothing changes.
            if !pw.is_empty() {
                assert!(
                    apply(
                        &p,
                        "wrong",
                        &Edit {
                            delete: vec!["s/c.txt".into()],
                            ..Default::default()
                        }
                    )
                    .is_err()
                );
                assert_eq!(fs_bytes(&p), before, "failed edit keeps the original");
            }
            let edit = Edit {
                delete: vec!["s/c.txt".into()],
                rename: Some(("s/docs".into(), "s/papers".into())),
                add: vec![AddItem {
                    name: "s/new.txt".into(),
                    abs: new.clone(),
                    is_dir: false,
                }],
                make_dirs: vec!["s/made".into()],
            };
            apply(&p, pw, &edit).unwrap_or_else(|e| panic!("pw={pw:?}: {e}"));
            let names: Vec<String> = list(&p, pw).unwrap().into_iter().map(|e| e.path).collect();
            for want in [
                "s/papers/a.txt",
                "s/papers/sub/b.txt",
                "s/new.txt",
                "s/made",
                "s/empty",
            ] {
                assert!(
                    names.contains(&want.to_string()),
                    "pw={pw:?} missing {want}: {names:?}"
                );
            }
            assert!(
                !names
                    .iter()
                    .any(|n| n == "s/c.txt" || n.starts_with("s/docs")),
                "{names:?}"
            );
            let times = sz_times(&p, pw);
            assert!(
                times.contains(&("s/papers/a.txt".into(), MTIME)),
                "{times:?}"
            );
            assert!(
                times.contains(&("s/papers/sub/b.txt".into(), MTIME)),
                "timestamps survive: {times:?}"
            );
            // Still protected the same way.
            if !pw.is_empty() {
                assert!(
                    extract(&p, &dir.path().join("bad"), &[], "").is_err(),
                    "stays encrypted"
                );
                assert_eq!(
                    sevenz_rust2::Archive::open(&p).is_err(),
                    hide_names,
                    "file names stay hidden only if they were"
                );
            }
            let out = dir.path().join("out");
            extract(&p, &out, &[], pw).unwrap();
            assert_eq!(
                std::fs::read_to_string(out.join("s/papers/a.txt")).unwrap(),
                "alpha"
            );
            assert_eq!(
                std::fs::read_to_string(out.join("s/new.txt")).unwrap(),
                "fresh"
            );
            assert!(out.join("s/made").is_dir());
            assert!(find_leftovers(&p, std::time::Duration::ZERO).is_empty());
            // Replace one file's content.
            apply(
                &p,
                pw,
                &Edit {
                    add: vec![AddItem {
                        name: "s/papers/a.txt".into(),
                        abs: new,
                        is_dir: false,
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
            let out2 = dir.path().join("out2");
            extract(&p, &out2, &[], pw).unwrap();
            assert_eq!(
                std::fs::read_to_string(out2.join("s/papers/a.txt")).unwrap(),
                "fresh"
            );
            assert_eq!(
                list(&p, pw)
                    .unwrap()
                    .iter()
                    .filter(|e| e.path == "s/papers/a.txt")
                    .count(),
                1
            );
        }
    }

    fn fs_bytes(p: &Path) -> Vec<u8> {
        std::fs::read(p).unwrap()
    }

    #[test]
    fn only_7z_and_tar_use_the_streaming_path() {
        assert!(
            supported(Kind::SevenZ)
                && supported(Kind::TarGz)
                && supported(Kind::Tar)
                && supported(Kind::TarZst)
        );
        assert!(!supported(Kind::Zip) && !supported(Kind::Rar));
    }
}
