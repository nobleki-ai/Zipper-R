use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Default)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub packed: Option<u64>,
    pub modified: String,
    pub is_dir: bool,
    pub encrypted: bool,
    pub crc: Option<u32>,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Kind {
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    TarLz4,
    Lz4,
    Gz,
    Bz2,
    Xz,
    Zst,
    Rar,
    SevenZ,
    Other,
}

impl Kind {
    /// Tar-family and single-stream formats share one streaming decoder.
    fn stream(self, f: File) -> Option<Box<dyn Read>> {
        Some(match self {
            Kind::Tar => Box::new(f),
            Kind::TarGz | Kind::Gz => Box::new(flate2::read::GzDecoder::new(f)),
            Kind::TarBz2 | Kind::Bz2 => Box::new(bzip2::read::BzDecoder::new(f)),
            Kind::TarXz | Kind::Xz => Box::new(liblzma::read::XzDecoder::new(f)),
            Kind::TarLz4 | Kind::Lz4 => Box::new(lz4_flex::frame::FrameDecoder::new(f)),
            Kind::TarZst | Kind::Zst => Box::new(zstd::stream::read::Decoder::new(f).ok()?),
            _ => return None,
        })
    }
    fn is_tar(self) -> bool {
        matches!(self, Kind::Tar | Kind::TarGz | Kind::TarBz2 | Kind::TarXz | Kind::TarZst | Kind::TarLz4)
    }
    fn is_single(self) -> bool {
        matches!(self, Kind::Gz | Kind::Bz2 | Kind::Xz | Kind::Zst | Kind::Lz4)
    }
    pub fn label(self, p: &Path) -> String {
        match self {
            Kind::Zip => "ZIP".into(),
            Kind::Tar => "TAR".into(),
            Kind::TarGz => "TAR.GZ".into(),
            Kind::TarBz2 => "TAR.BZ2".into(),
            Kind::TarXz => "TAR.XZ".into(),
            Kind::TarZst => "TAR.ZST".into(),
            Kind::TarLz4 => "TAR.LZ4".into(),
            Kind::Lz4 => "LZ4".into(),
            Kind::Gz => "GZIP".into(),
            Kind::Bz2 => "BZIP2".into(),
            Kind::Xz => "XZ".into(),
            Kind::Zst => "ZSTD".into(),
            Kind::Rar => "RAR".into(),
            Kind::SevenZ => "7Z".into(),
            Kind::Other => p.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or("ARCHIVE".into()),
        }
    }
}

pub fn kind(p: &Path) -> Kind {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
        Kind::TarGz
    } else if n.ends_with(".tar.bz2") || n.ends_with(".tbz2") {
        Kind::TarBz2
    } else if n.ends_with(".tar.xz") || n.ends_with(".txz") {
        Kind::TarXz
    } else if n.ends_with(".tar.zst") || n.ends_with(".tzst") {
        Kind::TarZst
    } else if n.ends_with(".tar.lz4") || n.ends_with(".tlz4") {
        Kind::TarLz4
    } else if n.ends_with(".lz4") {
        Kind::Lz4
    } else if n.ends_with(".gz") {
        Kind::Gz
    } else if n.ends_with(".bz2") {
        Kind::Bz2
    } else if n.ends_with(".xz") {
        Kind::Xz
    } else if n.ends_with(".zst") {
        Kind::Zst
    } else if n.ends_with(".rar") || n.ends_with(".cbr") {
        Kind::Rar
    } else if n.ends_with(".tar") {
        Kind::Tar
    } else if [".zip", ".jar", ".cbz", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".epub", ".apk", ".war", ".ear", ".whl", ".nupkg", ".vsix", ".xpi"].iter().any(|e| n.ends_with(e)) {
        Kind::Zip
    } else if n.ends_with(".7z") {
        Kind::SevenZ
    } else {
        Kind::Other
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn fmt_date(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> String {
    let m = MONTHS.get((mo.max(1) - 1) as usize).copied().unwrap_or("???");
    format!("{:02} {} {} {:02}:{:02}", d, m, y, h, mi)
}

fn fmt_epoch(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    fmt_date(y, m, d, ((secs % 86400) / 3600) as i64, ((secs % 3600) / 60) as i64)
}

pub fn find_7z() -> Option<PathBuf> {
    let cands = [
        r"C:\Program Files\7-Zip\7z.exe",
        r"C:\Program Files (x86)\7-Zip\7z.exe",
        "/usr/bin/7z",
        "/usr/bin/7zz",
        "/usr/local/bin/7z",
        "/opt/homebrew/bin/7z",
    ];
    for c in cands {
        if Path::new(c).exists() {
            return Some(c.into());
        }
    }
    for n in ["7z", "7zz", "7za"] {
        if Command::new(n).arg("-h").output().is_ok() {
            return Some(n.into());
        }
    }
    None
}

const NO7Z: &str = "This format needs 7-Zip installed (7z not found).";

fn norm(s: &str) -> String {
    let s = s.replace('\\', "/");
    let s = s.trim_end_matches('/');
    s.strip_prefix("./").unwrap_or(s).to_string()
}

fn tar_list<R: Read>(r: R) -> Result<Vec<Entry>, String> {
    let mut a = tar::Archive::new(r);
    let mut v = vec![];
    for e in a.entries().map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let path = norm(&e.path().map_err(|e| e.to_string())?.to_string_lossy());
        if path.is_empty() || path == "." {
            continue;
        }
        v.push(Entry {
            path,
            size: e.size(),
            packed: None,
            modified: e.header().mtime().map(fmt_epoch).unwrap_or_default(),
            is_dir: e.header().entry_type().is_dir(),
            encrypted: false,
            crc: None,
        });
    }
    Ok(v)
}

fn external_list(p: &Path) -> Result<Vec<Entry>, String> {
    let exe = find_7z().ok_or(NO7Z)?;
    let out = Command::new(exe).arg("l").arg("-slt").arg("-ba").arg(p).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stdout).lines().last().unwrap_or("7-Zip could not read this file").to_string());
    }
    let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let mut v = vec![];
    for block in text.split("\n\n").filter(|b| b.contains("Path = ")) {
        let mut e = Entry::default();
        for l in block.lines() {
            if let Some(x) = l.strip_prefix("Path = ") {
                e.path = norm(x.trim());
            } else if let Some(x) = l.strip_prefix("Size = ") {
                e.size = x.trim().parse().unwrap_or(0);
            } else if let Some(x) = l.strip_prefix("Packed Size = ") {
                e.packed = x.trim().parse().ok();
            } else if let Some(x) = l.strip_prefix("Folder = ") {
                e.is_dir = x.trim() == "+";
            } else if let Some(x) = l.strip_prefix("Encrypted = ") {
                e.encrypted = x.trim() == "+";
            } else if let Some(x) = l.strip_prefix("Modified = ") {
                let n: Vec<i64> = x.split(|c: char| !c.is_ascii_digit()).filter_map(|s| s.parse().ok()).collect();
                if n.len() >= 5 {
                    e.modified = fmt_date(n[0], n[1], n[2], n[3], n[4]);
                }
            }
        }
        v.push(e);
    }
    Ok(v)
}

pub fn list(p: &Path, pw: &str) -> Result<Vec<Entry>, String> {
    let open = || File::open(p).map_err(|e| e.to_string());
    match kind(p) {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(open()?).map_err(|e| e.to_string())?;
            let mut v = vec![];
            for i in 0..z.len() {
                let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
                v.push(Entry {
                    path: norm(&f.name().map(|s| s.to_string()).unwrap_or_default()),
                    size: f.size(),
                    packed: Some(f.compressed_size()),
                    modified: f
                        .last_modified()
                        .map(|t| fmt_date(t.year() as i64, t.month() as i64, t.day() as i64, t.hour() as i64, t.minute() as i64))
                        .unwrap_or_default(),
                    is_dir: f.is_dir(),
                    encrypted: f.encrypted(),
                    crc: Some(f.crc32()),
                });
            }
            Ok(v)
        }
        k if k.is_tar() => tar_list(k.stream(open()?).ok_or("Could not open this archive")?),
        k if k.is_single() => {
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("file".into());
            Ok(vec![Entry { path: name, packed: std::fs::metadata(p).ok().map(|m| m.len()), ..Default::default() }])
        }
        Kind::Rar => rar_list(p, pw),
        Kind::SevenZ => match sevenz_rust2::Archive::open(p) {
            Ok(a) => Ok(a
                .files
                .iter()
                .map(|f| Entry { path: norm(f.name()), size: f.size(), is_dir: f.is_directory(), ..Default::default() })
                .collect()),
            Err(_) => external_list(p),
        },
        _ => external_list(p),
    }
}

fn matches(name: &str, sel: &[String]) -> bool {
    let n = norm(name);
    sel.iter().any(|s| n == *s || n.starts_with(&format!("{s}/")))
}

/// Extract everything (`sel` empty) or only the chosen paths / folders.
pub fn extract(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let open = || File::open(p).map_err(|e| e.to_string());
    let all = sel.is_empty();
    match kind(p) {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(open()?).map_err(|e| e.to_string())?;
            for i in 0..z.len() {
                let name = z.by_index_raw(i).map_err(|e| e.to_string())?.name().map(|s| s.to_string()).unwrap_or_default();
                if !all && !matches(&name, sel) {
                    continue;
                }
                let mut f = if pw.is_empty() { z.by_index(i) } else { z.by_index_decrypt(i, pw.as_bytes()) }.map_err(zip_err)?;
                let Some(rel) = f.enclosed_name() else { continue };
                let out = dest.join(rel);
                if f.is_dir() {
                    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                } else {
                    if let Some(par) = out.parent() {
                        std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
                    }
                    let mut o = File::create(&out).map_err(|e| e.to_string())?;
                    std::io::copy(&mut f, &mut o).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        k if k.is_tar() => tar_extract(k.stream(open()?).ok_or("Could not open this archive")?, dest, sel),
        k if k.is_single() => {
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("file".into());
            let mut r = k.stream(open()?).ok_or("Could not open this archive")?;
            let mut o = File::create(dest.join(name)).map_err(|e| e.to_string())?;
            std::io::copy(&mut r, &mut o).map(|_| ()).map_err(|e| e.to_string())
        }
        Kind::Rar => rar_extract(p, dest, sel, pw),
        Kind::SevenZ => {
            if all {
                if sevenz_rust2::decompress_file_with_password(p, dest, sevenz_rust2::Password::from(pw)).is_ok() {
                    return Ok(());
                }
            } else if sz_extract_some(p, dest, sel, pw).is_ok() {
                return Ok(());
            }
            external_extract(p, dest, sel)
        }
        _ => external_extract(p, dest, sel),
    }
}

fn tar_extract<R: Read>(r: R, dest: &Path, sel: &[String]) -> Result<(), String> {
    let mut a = tar::Archive::new(r);
    if sel.is_empty() {
        return a.unpack(dest).map_err(|e| e.to_string());
    }
    for e in a.entries().map_err(|e| e.to_string())? {
        let mut e = e.map_err(|e| e.to_string())?;
        let name = e.path().map_err(|e| e.to_string())?.to_string_lossy().to_string();
        if matches(&name, sel) {
            e.unpack_in(dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn sz_extract_some(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    let mut r = sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::from(pw)).map_err(|e| e.to_string())?;
    r.for_each_entries(|entry, reader| {
        if matches(entry.name(), sel) {
            let out = dest.join(norm(entry.name()));
            if entry.is_directory() {
                std::fs::create_dir_all(&out)?;
            } else {
                if let Some(par) = out.parent() {
                    std::fs::create_dir_all(par)?;
                }
                std::io::copy(reader, &mut File::create(&out)?)?;
            }
        } else {
            std::io::copy(reader, &mut std::io::sink())?;
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())
}

fn sz_test(p: &Path, pw: &str) -> Result<(), String> {
    let mut r = sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::from(pw)).map_err(|e| e.to_string())?;
    r.for_each_entries(|_, reader| {
        std::io::copy(reader, &mut std::io::sink())?;
        Ok(true)
    })
    .map_err(|e| e.to_string())
}

fn external_extract(p: &Path, dest: &Path, sel: &[String]) -> Result<(), String> {
    let exe = find_7z().ok_or(NO7Z)?;
    let mut o = std::ffi::OsString::from("-o");
    o.push(dest);
    let out = Command::new(exe).arg("x").arg("-y").arg(o).arg(p).args(sel).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err("7-Zip could not extract this file".into()) }
}

/// Read every file to check the archive is intact.
pub fn test(p: &Path, pw: &str) -> Result<(), String> {
    let open = || File::open(p).map_err(|e| e.to_string());
    let sink = |r: &mut dyn Read| std::io::copy(r, &mut std::io::sink()).map(|_| ()).map_err(|e| e.to_string());
    fn tar_test<R: Read>(r: R, sink: &dyn Fn(&mut dyn Read) -> Result<(), String>) -> Result<(), String> {
        for e in tar::Archive::new(r).entries().map_err(|e| e.to_string())? {
            sink(&mut e.map_err(|e| e.to_string())?)?;
        }
        Ok(())
    }
    match kind(p) {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(open()?).map_err(|e| e.to_string())?;
            for i in 0..z.len() {
                let mut f = if pw.is_empty() { z.by_index(i) } else { z.by_index_decrypt(i, pw.as_bytes()) }.map_err(zip_err)?;
                sink(&mut f)?;
            }
            Ok(())
        }
        k if k.is_tar() => tar_test(k.stream(open()?).ok_or("Could not open this archive")?, &sink),
        k if k.is_single() => sink(&mut k.stream(open()?).ok_or("Could not open this archive")?),
        Kind::Rar => rar_test(p, pw),
        Kind::SevenZ if sz_test(p, pw).is_ok() => Ok(()),
        _ => {
            let exe = find_7z().ok_or(NO7Z)?;
            let out = Command::new(exe).arg("t").arg(p).output().map_err(|e| e.to_string())?;
            if out.status.success() { Ok(()) } else { Err("7-Zip found errors in this archive".into()) }
        }
    }
}

fn zip_err(e: zip::result::ZipError) -> String {
    let s = e.to_string();
    if s.to_lowercase().contains("password") { "Password needed or incorrect".into() } else { s }
}

/// True when any file inside a zip is password protected.
pub fn is_encrypted(entries: &[Entry]) -> bool {
    entries.iter().any(|e| e.encrypted)
}

fn rewrite_zip(
    p: &Path,
    f: impl FnOnce(&mut zip::ZipArchive<File>, &mut zip::ZipWriter<File>) -> Result<(), String>,
) -> Result<(), String> {
    let mut z = zip::ZipArchive::new(File::open(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("zip.tmp");
    let mut w = zip::ZipWriter::new(File::create(&tmp).map_err(|e| e.to_string())?);
    let r = f(&mut z, &mut w).and_then(|_| w.finish().map(|_| ()).map_err(|e| e.to_string()));
    drop(z);
    match r {
        Ok(()) => std::fs::rename(&tmp, p).map_err(|e| e.to_string()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// level: 0 = store, 1..=9 = deflate level
fn opts(level: u8) -> zip::write::SimpleFileOptions {
    let o = zip::write::SimpleFileOptions::default();
    if level == 0 {
        o.compression_method(zip::CompressionMethod::Stored)
    } else {
        o.compression_method(zip::CompressionMethod::Deflated).compression_level(Some(level as i64))
    }
}

pub fn add_files(p: &Path, files: &[PathBuf], prefix: &str, level: u8, pw: &str) -> Result<(), String> {
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| {
            for f in files {
                let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                let dest = under(d, &format!("{prefix}{name}"))?;
                if let Some(par) = dest.parent() {
                    std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
                }
                std::fs::copy(f, &dest).map_err(|e| e.to_string())?;
            }
            Ok(())
        });
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            w.raw_copy_file(z.by_index_raw(i).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        for f in files {
            let name = format!("{prefix}{}", f.file_name().unwrap_or_default().to_string_lossy());
            w.start_file(name, opts(level)).map_err(|e| e.to_string())?;
            std::io::copy(&mut File::open(f).map_err(|e| e.to_string())?, w).map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

pub fn delete_entries(p: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| {
            for s in sel {
                let path = under(d, s)?;
                if path.is_dir() {
                    std::fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
                } else if path.exists() {
                    std::fs::remove_file(&path).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        });
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = f.name().map(|s| s.to_string()).unwrap_or_default();
            if !matches(&name, sel) {
                w.raw_copy_file(f).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

/// Re-writes the zip with AES-256 encryption on every file.
pub fn encrypt_zip(p: &Path, pw: &str, level: u8, old_pw: &str) -> Result<(), String> {
    if kind(p) == Kind::Rar {
        return edit_via_dir(p, old_pw, Some(pw), |_| Ok(()));
    }
    if kind(p) != Kind::Zip {
        return Err("Encryption works with ZIP and RAR archives for now".into());
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(zip_err)?;
            let name = f.name().map(|s| s.to_string()).unwrap_or_default();
            let o = opts(level).with_aes_encryption(zip::AesMode::Aes256, pw);
            if f.is_dir() {
                w.add_directory(name, o).map_err(|e| e.to_string())?;
            } else {
                w.start_file(name, o).map_err(|e| e.to_string())?;
                std::io::copy(&mut f, w).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

/// Cuts any file into numbered parts (.001, .002 …) of at most `mb` megabytes.
pub fn split(p: &Path, mb: u64) -> Result<usize, String> {
    let size = mb.max(1) * 1024 * 1024;
    let mut f = File::open(p).map_err(|e| e.to_string())?;
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut n = 0;
    loop {
        let mut buf = Vec::new();
        let got = (&mut f).take(size).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        if got == 0 {
            break;
        }
        n += 1;
        std::fs::write(p.with_file_name(format!("{name}.{n:03}")), &buf).map_err(|e| e.to_string())?;
    }
    Ok(n)
}


#[derive(Clone, Copy, PartialEq)]
pub enum OutFmt {
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    TarLz4,
    SevenZ,
    Rar,
}

impl OutFmt {
    pub const ALL: [OutFmt; 9] = [OutFmt::Zip, OutFmt::SevenZ, OutFmt::Rar, OutFmt::Tar, OutFmt::TarGz, OutFmt::TarBz2, OutFmt::TarXz, OutFmt::TarZst, OutFmt::TarLz4];
    pub fn label(self) -> &'static str {
        match self {
            OutFmt::Zip => "ZIP",
            OutFmt::Tar => "TAR",
            OutFmt::TarGz => "TAR.GZ (gzip)",
            OutFmt::TarBz2 => "TAR.BZ2 (bzip2)",
            OutFmt::TarXz => "TAR.XZ (xz)",
            OutFmt::TarZst => "TAR.ZST (zstd)",
            OutFmt::SevenZ => "7Z",
            OutFmt::Rar => "RAR (RAR5)",
            OutFmt::TarLz4 => "TAR.LZ4 (lz4)",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            OutFmt::Zip => "zip",
            OutFmt::Tar => "tar",
            OutFmt::TarGz => "tar.gz",
            OutFmt::TarBz2 => "tar.bz2",
            OutFmt::TarXz => "tar.xz",
            OutFmt::TarZst => "tar.zst",
            OutFmt::SevenZ => "7z",
            OutFmt::Rar => "rar",
            OutFmt::TarLz4 => "tar.lz4",
        }
    }
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(PathBuf, bool)>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let rel = p.strip_prefix(base).unwrap_or(&p).to_path_buf();
        if p.is_dir() {
            out.push((rel, true));
            walk(&p, base, out)?;
        } else {
            out.push((rel, false));
        }
    }
    Ok(())
}

fn pack(dir: &Path, dest: &Path, fmt: OutFmt, pw: &str) -> Result<(), String> {
    let e = |x: std::io::Error| x.to_string();
    let f = || File::create(dest).map_err(|x| x.to_string());
    match fmt {
        OutFmt::Zip => {
            let mut w = zip::ZipWriter::new(f()?);
            let mut items = vec![];
            walk(dir, dir, &mut items).map_err(e)?;
            for (rel, is_dir) in items {
                let name = rel.to_string_lossy().replace('\\', "/");
                if is_dir {
                    w.add_directory(name, opts(6)).map_err(|x| x.to_string())?;
                } else {
                    w.start_file(name, opts(6)).map_err(|x| x.to_string())?;
                    std::io::copy(&mut File::open(dir.join(&rel)).map_err(e)?, &mut w).map_err(e)?;
                }
            }
            w.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::Tar => {
            let mut b = tar::Builder::new(f()?);
            b.append_dir_all(".", dir).map_err(e)?;
            b.finish().map_err(e)
        }
        OutFmt::TarGz => {
            let mut b = tar::Builder::new(flate2::write::GzEncoder::new(f()?, flate2::Compression::default()));
            b.append_dir_all(".", dir).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarBz2 => {
            let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(f()?, bzip2::Compression::default()));
            b.append_dir_all(".", dir).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarXz => {
            let mut b = tar::Builder::new(liblzma::write::XzEncoder::new(f()?, 6));
            b.append_dir_all(".", dir).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarZst => {
            let mut b = tar::Builder::new(zstd::stream::write::Encoder::new(f()?, 3).map_err(e)?);
            b.append_dir_all(".", dir).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::SevenZ => sevenz_rust2::compress_to_path(dir, dest).map_err(|x| x.to_string()),
        OutFmt::TarLz4 => {
            let mut b = tar::Builder::new(lz4_flex::frame::FrameEncoder::new(f()?));
            b.append_dir_all(".", dir).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::Rar => {
            let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50);
            if !pw.is_empty() {
                b = b.password(Some(pw.as_bytes().to_vec()));
            }
            let mut items = vec![];
            walk(dir, dir, &mut items).map_err(e)?;
            for (rel, is_dir) in items {
                let name = rel.to_string_lossy().replace('\\', "/").into_bytes();
                if is_dir {
                    b.add_directory(name, None, None).map_err(|x| x.to_string())?;
                } else {
                    b.add_path(&dir.join(&rel), &name).map_err(|x| x.to_string())?;
                }
            }
            b.write_to_path(dest, None).map_err(|x| x.to_string())
        }
    }
}

/// Re-packs the contents of any readable archive into another format.
pub fn convert(src: &Path, pw: &str, dest: &Path, fmt: OutFmt) -> Result<(), String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("zipper-conv-{stamp}"));
    let r = extract(src, &tmp, &[], pw).and_then(|_| pack(&tmp, dest, fmt, ""));
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

pub fn rename_entry(p: &Path, old: &str, new: &str, pw: &str) -> Result<(), String> {
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| {
            let (a, b) = (under(d, old)?, under(d, new)?);
            if let Some(par) = b.parent() {
                std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
            }
            std::fs::rename(a, b).map_err(|e| e.to_string())
        });
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = f.name().map(|s| s.to_string()).unwrap_or_default();
            if matches(&name, &[old.to_string()]) {
                let rest = name.strip_prefix(old).unwrap_or("");
                w.raw_copy_file_rename(f, format!("{new}{rest}")).map_err(|e| e.to_string())?;
            } else {
                w.raw_copy_file(f).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

pub fn make_dir(p: &Path, path: &str, pw: &str) -> Result<(), String> {
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| std::fs::create_dir_all(under(d, path)?).map_err(|e| e.to_string()));
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            w.raw_copy_file(z.by_index_raw(i).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        w.add_directory(path.to_string(), opts(0)).map_err(|e| e.to_string())
    })
}

fn fresh_tmp(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("zipper-{tag}-{stamp}"))
}

/// Reads one file out of any archive (used by the preview).
pub fn read_entry(p: &Path, path: &str, pw: &str) -> Result<Vec<u8>, String> {
    let tmp = fresh_tmp("view");
    let r = extract(p, &tmp, &[path.to_string()], pw).and_then(|_| std::fs::read(tmp.join(path)).map_err(|e| e.to_string()));
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// Unpacks the chosen items into a fresh temp folder (used when dragging files out).
pub fn extract_to_temp(p: &Path, sel: &[String], pw: &str) -> Result<PathBuf, String> {
    let tmp = fresh_tmp("drag");
    extract(p, &tmp, sel, pw)?;
    Ok(tmp)
}






// ---------------------------------------------------------------- RAR (via the `rars` crate)

fn rar_open(p: &Path, pw: &str) -> Result<rars::Archive, String> {
    let opts = if pw.is_empty() { rars::ArchiveReadOptions::default() } else { rars::ArchiveReadOptions::with_password(pw.as_bytes()) };
    rars::ArchiveReader::read_path_with_options(p, opts).map_err(|e| e.to_string())
}

fn rar_list(p: &Path, pw: &str) -> Result<Vec<Entry>, String> {
    let a = rar_open(p, pw)?;
    let mut v = vec![];
    for m in a.members() {
        let meta = &m.meta;
        v.push(Entry {
            path: norm(&String::from_utf8_lossy(&meta.name)),
            size: meta.unpacked_size,
            packed: Some(meta.packed_size),
            modified: meta.modification_time().map(|t| fmt_epoch(t.unix_seconds().max(0) as u64)).unwrap_or_default(),
            is_dir: meta.is_directory,
            encrypted: meta.is_encrypted,
            crc: m.crc32(),
        });
    }
    Ok(v)
}

/// Keeps extracted names inside the destination folder.
fn safe_rel(name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p if p.contains(':') => return None,
            p => out.push(p),
        }
    }
    if out.as_os_str().is_empty() { None } else { Some(out) }
}

fn rar_extract(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    let a = rar_open(p, pw)?;
    let all = sel.is_empty();
    a.extract_to(if pw.is_empty() { None } else { Some(pw.as_bytes()) }, |meta| {
        let name = norm(&meta.name_lossy());
        let skip: Box<dyn Write> = Box::new(std::io::sink());
        if !all && !matches(&name, sel) {
            return Ok(skip);
        }
        let Some(rel) = safe_rel(&name) else { return Ok(skip) };
        let out = dest.join(rel);
        if meta.is_directory {
            std::fs::create_dir_all(&out)?;
            return Ok(skip);
        }
        if let Some(par) = out.parent() {
            std::fs::create_dir_all(par)?;
        }
        let w: Box<dyn Write> = Box::new(File::create(&out)?);
        Ok(w)
    })
    .map_err(|e| e.to_string())
}

fn rar_test(p: &Path, pw: &str) -> Result<(), String> {
    rar_open(p, pw)?.test(if pw.is_empty() { None } else { Some(pw.as_bytes()) }).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- editing any writable format

fn out_fmt_of(k: Kind) -> Option<OutFmt> {
    Some(match k {
        Kind::Zip => OutFmt::Zip,
        Kind::Tar => OutFmt::Tar,
        Kind::TarGz => OutFmt::TarGz,
        Kind::TarBz2 => OutFmt::TarBz2,
        Kind::TarXz => OutFmt::TarXz,
        Kind::TarZst => OutFmt::TarZst,
        Kind::TarLz4 => OutFmt::TarLz4,
        Kind::SevenZ => OutFmt::SevenZ,
        Kind::Rar => OutFmt::Rar,
        _ => return None,
    })
}

/// True when the app can rewrite this kind of archive (add, delete, rename, new folder).
pub fn can_edit(p: &Path) -> bool {
    out_fmt_of(kind(p)).is_some()
}

/// Unpacks to a scratch folder, lets `op` change it, then packs it back in the same format.
fn edit_via_dir(p: &Path, pw: &str, new_pw: Option<&str>, op: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let fmt = out_fmt_of(kind(p)).ok_or("Editing isn't supported for this format")?;
    let tmp = fresh_tmp("edit");
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let out = p.with_file_name(format!("{name}.zipper-tmp"));
    let r = (|| {
        extract(p, &tmp, &[], pw)?;
        op(&tmp)?;
        pack(&tmp, &out, fmt, new_pw.unwrap_or(pw))?;
        std::fs::rename(&out, p).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    if r.is_err() {
        let _ = std::fs::remove_file(&out);
    }
    r
}

fn under(root: &Path, rel: &str) -> Result<PathBuf, String> {
    safe_rel(rel).map(|r| root.join(r)).ok_or_else(|| "Invalid name".to_string())
}



