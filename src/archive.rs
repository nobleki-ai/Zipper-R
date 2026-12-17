use crate::progress;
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
    Iso,
    Cpio,
    Ar,
    Cab,
    Lha,
    Sit,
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
            Kind::Iso => "ISO".into(),
            Kind::Cpio => "CPIO".into(),
            Kind::Ar => "AR".into(),
            Kind::Cab => "CAB".into(),
            Kind::Lha => "LHA".into(),
            Kind::Sit => "STUFFIT".into(),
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

/// Old-style RAR volume names: .r00 .r01 … .s00 … .z99
fn is_old_rar_part(n: &str) -> bool {
    let b = n.as_bytes();
    b.len() > 4 && b[b.len() - 4] == b'.' && (b'r'..=b'z').contains(&b[b.len() - 3]) && b[b.len() - 2].is_ascii_digit() && b[b.len() - 1].is_ascii_digit()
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
    } else if n.ends_with(".iso") || n.ends_with(".img") && false {
        Kind::Iso
    } else if n.ends_with(".cpio") {
        Kind::Cpio
    } else if n.ends_with(".deb") || n.ends_with(".a") || n.ends_with(".ar") || n.ends_with(".lib") || n.ends_with(".udeb") {
        Kind::Ar
    } else if n.ends_with(".cab") {
        Kind::Cab
    } else if n.ends_with(".lzh") || n.ends_with(".lha") {
        Kind::Lha
    } else if n.ends_with(".sit") {
        Kind::Sit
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
    } else if n.ends_with(".rar") || n.ends_with(".cbr") || is_old_rar_part(&n) {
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

pub(crate) fn fmt_epoch(secs: u64) -> String {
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

pub(crate) fn norm(s: &str) -> String {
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
        k @ (Kind::Iso | Kind::Cpio | Kind::Ar | Kind::Cab | Kind::Lha | Kind::Sit) => crate::extra::list(k, p),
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

pub(crate) fn matches(name: &str, sel: &[String]) -> bool {
    let n = norm(name);
    sel.iter().any(|s| n == *s || n.starts_with(&format!("{s}/")))
}

/// Extract everything (`sel` empty) or only the chosen paths / folders.
pub fn extract(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    progress::check().map_err(|e| e.to_string())?;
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
                    progress::copy(&name, f.size(), &mut f, &mut o).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        k if k.is_tar() => tar_extract(k.stream(open()?).ok_or("Could not open this archive")?, dest, sel),
        k if k.is_single() => {
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or("file".into());
            let mut r = k.stream(open()?).ok_or("Could not open this archive")?;
            let mut o = File::create(dest.join(&name)).map_err(|e| e.to_string())?;
            progress::copy(&name, 0, &mut r, &mut o).map(|_| ()).map_err(|e| e.to_string())
        }
        Kind::Rar => rar_extract(p, dest, sel, pw),
        k @ (Kind::Iso | Kind::Cpio | Kind::Ar | Kind::Cab | Kind::Lha | Kind::Sit) => crate::extra::extract(k, p, dest, sel, false),
        Kind::SevenZ => match sz_extract_some(p, dest, sel, pw) {
            Err(e) if e.to_lowercase().contains("unsupported") => external_extract(p, dest, sel)
                .map_err(|external| format!("{e}; {external}")),
            result => result,
        },
        _ => external_extract(p, dest, sel),
    }
}

fn tar_extract<R: Read>(r: R, dest: &Path, sel: &[String]) -> Result<(), String> {
    let mut a = tar::Archive::new(progress::FileReader(r));
    let mut directories = tar::Builder::new(Vec::new());
    for e in a.entries().map_err(|e| e.to_string())? {
        progress::check().map_err(|e| e.to_string())?;
        let mut e = e.map_err(|e| e.to_string())?;
        let name = norm(&e.path().map_err(|e| e.to_string())?.to_string_lossy());
        if sel.is_empty() || matches(&name, sel) {
            if sel.is_empty() && e.header().entry_type().is_dir() {
                let out = if name == "." || name.is_empty() { dest.to_path_buf() } else { under(dest, &name)? };
                std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
                // Restore directory permissions and times after their children, like Archive::unpack.
                directories.append_data(&mut e.header().clone(), &name, std::io::empty()).map_err(|e| e.to_string())?;
                continue;
            }
            let is_file = e.header().entry_type().is_file();
            if is_file { progress::start_file(&name, e.size()); }
            e.unpack_in(dest).map_err(|e| e.to_string())?;
            if is_file { progress::finish_file(); }
        }
    }
    progress::check().map_err(|e| e.to_string())?;
    let data = directories.into_inner().map_err(|e| e.to_string())?;
    tar::Archive::new(data.as_slice()).unpack(dest).map_err(|e| e.to_string())
}

fn sz_extract_some(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    let mut r = sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::from(pw)).map_err(|e| e.to_string())?;
    r.for_each_entries(|entry, reader| {
        progress::check()?;
        if sel.is_empty() || matches(entry.name(), sel) {
            let out = under(dest, &norm(entry.name())).map_err(std::io::Error::other)?;
            if entry.is_directory() {
                std::fs::create_dir_all(&out)?;
            } else {
                if let Some(par) = out.parent() {
                    std::fs::create_dir_all(par)?;
                }
                progress::copy(entry.name(), entry.size(), reader, File::create(&out)?)?;
            }
        } else {
            progress::copy_untracked(reader, &mut std::io::sink())?;
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())
}

fn sz_test(p: &Path, pw: &str) -> Result<(), String> {
    let mut r = sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::from(pw)).map_err(|e| e.to_string())?;
    r.for_each_entries(|entry, reader| {
        if !entry.is_directory() { progress::copy(entry.name(), entry.size(), reader, std::io::sink())?; }
        Ok(true)
    })
    .map_err(|e| e.to_string())
}

fn external_extract(p: &Path, dest: &Path, sel: &[String]) -> Result<(), String> {
    let exe = find_7z().ok_or(NO7Z)?;
    let mut o = std::ffi::OsString::from("-o");
    o.push(dest);
    let mut command = Command::new(exe);
    command.arg("x").arg("-y").arg("-bso0").arg("-bsp0").arg(o).arg(p).args(sel);
    run_external(command)
}

fn run_external(mut command: Command) -> Result<(), String> {
    use std::process::Stdio;
    use std::time::Duration;
    progress::check().map_err(|e| e.to_string())?;
    progress::phase("7-Zip is working (detailed progress unavailable)", 0, 0);
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let stderr = child.stderr.take().ok_or("Could not capture 7-Zip errors")?;
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        std::io::BufReader::new(stderr).read_to_string(&mut text).map(|_| text)
    });
    let result = loop {
        if let Err(e) = progress::check() {
            let killed = child.kill();
            let waited = child.wait();
            break match (killed, waited) {
                (_, Ok(_)) => Err(e.to_string()),
                (Err(k), _) => Err(format!("Could not stop 7-Zip: {k}")),
                (_, Err(w)) => Err(format!("Could not wait for 7-Zip: {w}")),
            };
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e.to_string());
            }
        }
    };
    let stderr = errors.join().map_err(|_| "Could not read 7-Zip errors")?.map_err(|e| e.to_string())?;
    let status = result?;
    if status.success() { Ok(()) } else { Err(format!("7-Zip failed ({status}): {}", stderr.trim())) }
}

/// Read every file to check the archive is intact.
pub fn test(p: &Path, pw: &str) -> Result<(), String> {
    progress::check().map_err(|e| e.to_string())?;
    let open = || File::open(p).map_err(|e| e.to_string());
    fn tar_test<R: Read>(r: R) -> Result<(), String> {
        for e in tar::Archive::new(progress::CancellableReader(r)).entries().map_err(|e| e.to_string())? {
            let mut e = e.map_err(|e| e.to_string())?;
            if e.header().entry_type().is_file() {
                let name = norm(&e.path().map_err(|e| e.to_string())?.to_string_lossy());
                progress::copy(&name, e.size(), &mut e, std::io::sink()).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    match kind(p) {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(open()?).map_err(|e| e.to_string())?;
            for i in 0..z.len() {
                let mut f = if pw.is_empty() { z.by_index(i) } else { z.by_index_decrypt(i, pw.as_bytes()) }.map_err(zip_err)?;
                if !f.is_dir() {
                    let name = f.name().map_err(|e| e.to_string())?.to_string();
                    progress::copy(&name, f.size(), &mut f, std::io::sink()).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        k if k.is_tar() => tar_test(k.stream(open()?).ok_or("Could not open this archive")?),
        k if k.is_single() => progress::copy(&p.file_stem().unwrap_or_default().to_string_lossy(), 0, &mut k.stream(open()?).ok_or("Could not open this archive")?, std::io::sink()).map(|_| ()).map_err(|e| e.to_string()),
        Kind::Rar => rar_test(p, pw),
        k @ (Kind::Iso | Kind::Cpio | Kind::Ar | Kind::Cab | Kind::Lha | Kind::Sit) => crate::extra::extract(k, p, Path::new(""), &[], true),
        Kind::SevenZ => match sz_test(p, pw) {
            Err(e) if e.to_lowercase().contains("unsupported") => {
                let mut command = Command::new(find_7z().ok_or_else(|| format!("{e}; {NO7Z}"))?);
                command.arg("t").arg("-bso0").arg("-bsp0").arg(p);
                run_external(command)
            }
            result => result,
        },
        _ => {
            let exe = find_7z().ok_or(NO7Z)?;
            let mut command = Command::new(exe);
            command.arg("t").arg("-bso0").arg("-bsp0").arg(p);
            run_external(command)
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
    f: impl FnOnce(&mut zip::ZipArchive<File>, &mut zip::ZipWriter<progress::CancellableWriter<File>>) -> Result<(), String>,
) -> Result<(), String> {
    progress::check().map_err(|e| e.to_string())?;
    progress::phase("Rewriting ZIP archive", 0, 0);
    let mut z = zip::ZipArchive::new(File::open(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("zip.tmp");
    let mut w = zip::ZipWriter::new(progress::CancellableWriter(File::create(&tmp).map_err(|e| e.to_string())?));
    let r = f(&mut z, &mut w).and_then(|_| w.finish().map(|_| ()).map_err(|e| e.to_string()))
        .and_then(|_| progress::check().map_err(|e| e.to_string()));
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
    let total = f.metadata().map_err(|e| e.to_string())?.len();
    let files = usize::try_from(total.div_ceil(size)).map_err(|e| e.to_string())?;
    progress::phase("Writing numbered parts", total, files);
    let mut remaining = total;
    let mut n = 0;
    while remaining > 0 {
        progress::check().map_err(|e| e.to_string())?;
        n += 1;
        let part = format!("{name}.{n:03}");
        let count = size.min(remaining);
        let output = File::create(p.with_file_name(&part)).map_err(|e| e.to_string())?;
        let copied = progress::copy(&part, count, &mut (&mut f).take(count), output).map_err(|e| e.to_string())?;
        if copied != count { return Err("The source file changed while splitting".into()); }
        remaining -= copied;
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
        progress::check()?;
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

fn append_tar<W: Write>(b: &mut tar::Builder<W>, dir: &Path, items: &[(PathBuf, bool)]) -> std::io::Result<()> {
    for (rel, is_dir) in items {
        progress::check()?;
        let path = dir.join(rel);
        if *is_dir {
            b.append_dir(rel, path)?;
        } else {
            let file = File::open(path)?;
            let metadata = file.metadata()?;
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&metadata);
            progress::start_file(&rel.to_string_lossy(), metadata.len());
            b.append_data(&mut header, rel, progress::FileReader(file))?;
            progress::finish_file();
        }
    }
    Ok(())
}

fn pack(dir: &Path, dest: &Path, fmt: OutFmt, pw: &str) -> Result<(), String> {
    let e = |x: std::io::Error| x.to_string();
    progress::check().map_err(e)?;
    let mut items = vec![];
    walk(dir, dir, &mut items).map_err(e)?;
    let mut total = 0;
    let mut files = 0;
    for (rel, is_dir) in &items {
        if !is_dir { total += std::fs::metadata(dir.join(rel)).map_err(e)?.len(); files += 1; }
    }
    progress::phase(&format!("Creating {} archive", fmt.label()), total, files);
    let f = || File::create(dest).map(progress::CancellableWriter).map_err(|x| x.to_string());
    match fmt {
        OutFmt::Zip => {
            let mut w = zip::ZipWriter::new(f()?);
            for (rel, is_dir) in items {
                let name = rel.to_string_lossy().replace('\\', "/");
                if is_dir {
                    w.add_directory(name, opts(6)).map_err(|x| x.to_string())?;
                } else {
                    w.start_file(name.clone(), opts(6)).map_err(|x| x.to_string())?;
                    let mut source = File::open(dir.join(&rel)).map_err(e)?;
                    progress::copy(&name, source.metadata().map_err(e)?.len(), &mut source, &mut w).map_err(e)?;
                }
            }
            w.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::Tar => {
            let mut b = tar::Builder::new(f()?);
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.finish().map_err(e)
        }
        OutFmt::TarGz => {
            let mut b = tar::Builder::new(flate2::write::GzEncoder::new(f()?, flate2::Compression::default()));
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarBz2 => {
            let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(f()?, bzip2::Compression::default()));
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarXz => {
            let mut b = tar::Builder::new(liblzma::write::XzEncoder::new(f()?, 6));
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarZst => {
            let mut b = tar::Builder::new(zstd::stream::write::Encoder::new(f()?, 3).map_err(e)?);
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::SevenZ => {
            let mut w = sevenz_rust2::ArchiveWriter::new(f()?).map_err(|x| x.to_string())?;
            for (rel, is_dir) in items {
                let path = dir.join(&rel);
                let name = rel.to_string_lossy().replace('\\', "/");
                let entry = sevenz_rust2::ArchiveEntry::from_path(&path, name.clone());
                if is_dir {
                    w.push_archive_entry::<&[u8]>(entry, None).map_err(|x| x.to_string())?;
                } else {
                    let file = File::open(path).map_err(e)?;
                    progress::start_file(&name, file.metadata().map_err(e)?.len());
                    w.push_archive_entry(entry, Some(progress::FileReader(file))).map_err(|x| x.to_string())?;
                    progress::finish_file();
                }
            }
            w.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::TarLz4 => {
            let mut b = tar::Builder::new(lz4_flex::frame::FrameEncoder::new(f()?));
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::Rar => {
            let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50);
            if !pw.is_empty() {
                b = b.password(Some(pw.as_bytes().to_vec()));
            }
            for (rel, is_dir) in items {
                let name = rel.to_string_lossy().replace('\\', "/").into_bytes();
                if is_dir {
                    b.add_directory(name, None, None).map_err(|x| x.to_string())?;
                } else {
                    b.add_path(&dir.join(&rel), &name).map_err(|x| x.to_string())?;
                }
            }
            let control = progress::current();
            b.write_to_path(dest, control.as_deref().map(|c| c as &dyn rars::WriteProgress)).map_err(|x| x.to_string())
        }
    }
}

/// Re-packs the contents of any readable archive into another format.
pub fn convert(src: &Path, pw: &str, dest: &Path, fmt: OutFmt) -> Result<(), String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("zipper-conv-{stamp}"));
    let staged = dest.with_file_name(format!(".{}-zipper-{stamp}.tmp", dest.file_name().unwrap_or_default().to_string_lossy()));
    let r = (|| {
        extract(src, &tmp, &[], pw)?;
        pack(&tmp, &staged, fmt, "")?;
        progress::check().map_err(|e| e.to_string())?;
        std::fs::rename(&staged, dest).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    if r.is_err() { let _ = std::fs::remove_file(&staged); }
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
    if kind(p) == Kind::Rar {
        let set = rar_set(p, pw)?;
        let members = rar_members(&set)?;
        let index = members.iter().position(|m| !m.meta.is_directory && norm(&String::from_utf8_lossy(&m.meta.name)) == norm(path))
            .ok_or_else(|| format!("File not found in archive: {path}"))?;
        return rar_read_at(&set, index, pw);
    }
    let tmp = fresh_tmp("view");
    let r = extract(p, &tmp, &[path.to_string()], pw).and_then(|_| {
        progress::check().map_err(|e| e.to_string())?;
        std::fs::read(tmp.join(path)).map_err(|e| e.to_string())
    });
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
    let control = progress::current();
    let mut opts = if pw.is_empty() { rars::ArchiveReadOptions::default() } else { rars::ArchiveReadOptions::with_password(pw.as_bytes()) };
    if let Some(c) = &control { opts = opts.with_cancellation(&c.cancel); }
    rars::ArchiveReader::read_path_with_options(p, opts).map_err(|e| e.to_string())
}

/// Finds the first volume of a multi-part set from any part's file name.
fn rar_first_volume(p: &Path) -> Option<PathBuf> {
    let vn = rars::volume_name::parse(p)?;
    match vn.naming {
        rars::volume_name::VolumeNaming::Part => rars::volume_name::part_style(p, 0, vn.width.max(1)),
        _ => {
            let upper = p.extension().and_then(|e| e.to_str()).map(|e| e.chars().next().is_some_and(|c| c.is_ascii_uppercase())).unwrap_or(false);
            Some(p.with_extension(if upper { "RAR" } else { "rar" }))
        }
    }
}

/// Finds the first ".part<N>" number in a file name and swaps it for `f(N)`, keeping any zero padding.
/// Handles odd names such as `name.part1_Downloadly.ir.rar` that the library's own naming rules miss.
fn part_path(p: &Path, f: &dyn Fn(u64) -> u64) -> Option<PathBuf> {
    let name = p.file_name()?.to_str()?;
    let low = name.to_ascii_lowercase();
    let mut from = 0;
    while let Some(pos) = low[from..].find(".part") {
        let s = from + pos + 5;
        let digits = low.as_bytes()[s..].iter().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 {
            let n: u64 = low[s..s + digits].parse().ok()?;
            let width = if low.as_bytes()[s] == b'0' { digits } else { 0 };
            let new = format!("{:0width$}", f(n));
            return Some(p.with_file_name(format!("{}{}{}", &name[..s], new, &name[s + digits..])));
        }
        from = s;
    }
    None
}

/// Opens a RAR file; when it is one part of a multi-volume set, opens the whole set.
fn rar_set(p: &Path, pw: &str) -> Result<Vec<rars::Archive>, String> {
    let a = rar_open(p, pw)?;
    if !a.is_volume() {
        return Ok(vec![a]);
    }
    let (first_path, first) = if a.is_first_volume() == Some(true) {
        (p.to_path_buf(), a)
    } else {
        let fp = [part_path(p, &|_| 1), rar_first_volume(p)]
            .into_iter()
            .flatten()
            .find(|c| c != p && c.exists())
            .or_else(|| rar_first_volume(p))
            .ok_or("This is a later part of a split RAR — open the first part (.part1.rar or .rar) instead")?;
        if !fp.exists() {
            return Err(format!("The first part of this split RAR is missing: {}", fp.file_name().unwrap_or_default().to_string_lossy()));
        }
        let first = rar_open(&fp, pw)?;
        (fp, first)
    };
    let mut set = vec![first];
    for i in 1..5000usize {
        if set.last().and_then(|a| a.has_next_volume()) == Some(false) {
            break;
        }
        let by_lib = set[0].volume_path(&first_path, i);
        let by_pattern = part_path(&first_path, &|n| n + i as u64);
        let found = [by_lib.clone(), by_pattern.clone()].into_iter().flatten().find(|c| c.exists());
        let Some(vp) = found.clone().or(by_pattern).or(by_lib) else { break };
        if found.is_none() {
            if set.last().and_then(|a| a.has_next_volume()) == Some(true) {
                return Err(format!("A part of this split RAR is missing: {}", vp.file_name().unwrap_or_default().to_string_lossy()));
            }
            break;
        }
        set.push(rar_open(&vp, pw)?);
    }
    Ok(set)
}

fn rar_members(set: &[rars::Archive]) -> Result<Vec<rars::ArchiveMember>, String> {
    if set.len() > 1 { rars::volume_members(set).map_err(|e| e.to_string()) } else { Ok(set[0].members().collect()) }
}

fn rar_read_at(set: &[rars::Archive], index: usize, pw: &str) -> Result<Vec<u8>, String> {
    let pw = if pw.is_empty() { None } else { Some(pw.as_bytes()) };
    let control = progress::current();
    let mut opts = rars::ArchiveReadOptions::with_optional_password(pw);
    if let Some(c) = &control { opts = opts.with_cancellation(&c.cancel); }
    let bytes = if set.len() > 1 {
        let members = rar_members(set)?;
        let meta = &members.get(index).ok_or("File not found in archive")?.meta;
        let name = norm(&String::from_utf8_lossy(&meta.name));
        progress::start_file(&name, meta.unpacked_size);
        let bytes = rars::read_volume_member_at_with_options(set, index, opts).map_err(|e| e.to_string())?
            .ok_or("The selected entry has no file contents")?;
        progress::copy(&name, meta.unpacked_size, &mut bytes.as_slice(), std::io::sink()).map_err(|e| e.to_string())?;
        bytes
    } else {
        let mut result = set[0].read_members_at_wrapped(&[index], opts, |member, writer| {
            let name = norm(&String::from_utf8_lossy(&member.meta.name));
            Box::new(progress::TrackedWriter::new(writer, &name, member.meta.unpacked_size))
        }).map_err(|e| e.to_string())?;
        result.pop().flatten().ok_or("The selected entry has no file contents")?
    };
    progress::check().map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn rar_list(p: &Path, pw: &str) -> Result<Vec<Entry>, String> {
    let set = rar_set(p, pw)?;
    let members = rar_members(&set)?;
    let mut v = vec![];
    for m in &members {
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
pub(crate) fn safe_rel(name: &str) -> Option<PathBuf> {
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
    let set = rar_set(p, pw)?;
    let all = sel.is_empty();
    let members = rar_members(&set)?;
    let sizes: std::collections::HashMap<String, u64> = members.iter().map(|m|
        (norm(&String::from_utf8_lossy(&m.meta.name)), m.meta.unpacked_size)).collect();
    let chosen: std::collections::HashSet<usize> = members.iter().enumerate()
        .filter(|(_, m)| matches(&String::from_utf8_lossy(&m.meta.name), sel))
        .map(|(i, _)| i).collect();
    if !all && chosen.is_empty() {
        return Err("The selected paths were not found in this archive".into());
    }
    if chosen.len() == 1 {
        let index = *chosen.iter().next().unwrap();
        let meta = &members[index].meta;
        // Bound buffering, while letting tiny files bypass unrelated split payloads entirely.
        if !meta.is_directory && meta.unpacked_size <= 30 * 1024 * 1024 {
            let name = norm(&String::from_utf8_lossy(&meta.name));
            let out = under(dest, &name)?;
            let bytes = rar_read_at(&set, index, pw)?;
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            progress::check().map_err(|e| e.to_string())?;
            return std::fs::write(out, bytes).map_err(|e| e.to_string());
        }
    }
    let open = |meta: &rars::ExtractedEntryMeta| -> rars::Result<Box<dyn Write>> {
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
        let w: Box<dyn Write> = Box::new(progress::TrackedWriter::new(File::create(&out)?, &name, sizes.get(&name).copied().unwrap_or(0)));
        Ok(w)
    };
    // A damaged file must not stop the others: carry on, keep whatever could be recovered
    // and report the damaged ones at the end.
    let failed = std::sync::Mutex::new(Vec::<String>::new());
    let handler = |m: &rars::ArchiveMember, e: &rars::Error| -> rars::Result<rars::ExtractionErrorAction> {
        let name = norm(&String::from_utf8_lossy(&m.meta.name));
        if all || matches(&name, sel) {
            let short = name.rsplit('/').next().unwrap_or(&name).to_string();
            if let Ok(mut f) = failed.lock() {
                f.push(format!("{short} ({e})"));
            }
        }
        Ok(rars::ExtractionErrorAction::Continue)
    };
    let pwb = if pw.is_empty() { None } else { Some(pw.as_bytes()) };
    let control = progress::current();
    let mut opts = rars::ArchiveReadOptions::with_optional_password(pwb);
    if let Some(c) = &control { opts = opts.with_cancellation(&c.cancel); }
    if !all {
        for &index in &chosen {
            under(dest, &norm(&String::from_utf8_lossy(&members[index].meta.name)))?;
        }
        let selection = rars::extract_engine::VolumeSelection { members: &chosen, last_volume: None };
        return rars::extract_engine::walk_selected_volumes(
            rars::extract_engine::VolumeSet::Opened(&set), opts, &selection,
            &mut |_, meta| open(meta),
            &mut |_, _| Err(std::io::Error::other("Links cannot be opened as archive files").into()),
        ).map_err(|e| e.to_string());
    }
    let opts = opts.with_member_error_handler(&handler).with_salvage(true);
    if set.len() > 1 {
        rars::extract_volumes_to_with_options(&set, opts, open).map_err(|e| e.to_string())?;
    } else {
        set[0].extract_to_with_options(opts, open).map_err(|e| e.to_string())?;
    }
    let failed = failed.into_inner().unwrap_or_default();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} file(s) could not be fully extracted — the archive is damaged or incomplete. Recovered what was possible. First problem: {}",
            failed.len(),
            failed[0]
        ))
    }
}
fn rar_test(p: &Path, pw: &str) -> Result<(), String> {
    let set = rar_set(p, pw)?;
    let sizes: std::collections::HashMap<String, u64> = rar_members(&set)?.iter().map(|m|
        (norm(&String::from_utf8_lossy(&m.meta.name)), m.meta.unpacked_size)).collect();
    let pwb = if pw.is_empty() { None } else { Some(pw.as_bytes()) };
    let control = progress::current();
    let mut opts = rars::ArchiveReadOptions::with_optional_password(pwb);
    if let Some(c) = &control { opts = opts.with_cancellation(&c.cancel); }
    let open = |meta: &rars::ExtractedEntryMeta| -> rars::Result<Box<dyn Write>> {
        if meta.is_directory { return Ok(Box::new(std::io::sink())); }
        let name = norm(&meta.name_lossy());
        Ok(Box::new(progress::TrackedWriter::new(std::io::sink(), &name, sizes.get(&name).copied().unwrap_or(0))))
    };
    if set.len() > 1 {
        rars::extract_volumes_with_links(&set, opts, open, |_, _| Ok(())).map_err(|e| e.to_string())
    } else {
        set[0].extract_with_control(opts, |member| {
            if member.meta.is_directory { return Ok(rars::ExtractionDecision::Skip); }
            let name = norm(&String::from_utf8_lossy(&member.meta.name));
            Ok(rars::ExtractionDecision::Extract(Box::new(progress::TrackedWriter::new(std::io::sink(), &name, member.meta.unpacked_size))))
        }).map(|_| ()).map_err(|e| e.to_string())
    }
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
    if kind(p) == Kind::Rar && rar_open(p, "").map(|a| a.is_volume()).unwrap_or(false) {
        return false;
    }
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
        progress::check().map_err(|e| e.to_string())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let name = fresh_tmp("selected-test").file_name().unwrap().to_owned();
            let path = std::env::current_dir().unwrap().join("target").join(name);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn udf_and_bridge_discs_list_and_read_only_selected_files() {
        use hadris_fs::{Content, Node, Tree};
        use hadris_storage::host::FileDevice;
        let f = Fixture::new();
        let mut tree = Tree::new();
        tree.insert("docs/readme.txt", Node::file(Content::bytes("selected UDF contents"))).unwrap();
        tree.insert("unrelated.bin", Node::file(Content::bytes(vec![37; 150_000]))).unwrap();
        tree.insert("empty.txt", Node::file(Content::bytes(""))).unwrap();
        for mode in ["udf", "bridge", "iso9660"] {
            let path = f.0.join(format!("{mode}.iso"));
            let device = FileDevice::new(File::create(&path).unwrap()).unwrap();
            match mode {
                "udf" => { hadris_udf::sync::write(device, &tree, &Default::default()).unwrap(); }
                "bridge" => { hadris_udf::sync::write_bridge(device, &tree, &Default::default(), &Default::default()).unwrap(); }
                _ => { hadris_iso::sync::write(device, &tree, &Default::default()).unwrap(); }
            }
            assert_eq!(crate::udf::detected(&path).unwrap(), mode != "iso9660");
            let listing = list(&path, "").unwrap();
            let readme = listing.iter().find(|e| e.path.eq_ignore_ascii_case("docs/readme.txt")).expect(mode);
            let c = progress::Control::new("Reading", 21, 1);
            assert_eq!(progress::run(c.clone(), || read_entry(&path, &readme.path, "")).unwrap(), b"selected UDF contents");
            assert_eq!((c.snapshot().done, c.snapshot().finished), (21, 1));
            let dest = f.0.join(format!("out-{mode}"));
            extract(&path, &dest, &[readme.path.clone()], "").unwrap();
            assert_eq!(std::fs::read(dest.join(&readme.path)).unwrap(), b"selected UDF contents");
            assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
            assert!(!dest.join("unrelated.bin").exists());
            let empty = listing.iter().find(|e| e.path.eq_ignore_ascii_case("empty.txt")).unwrap();
            assert!(read_entry(&path, &empty.path, "").unwrap().is_empty());
            let verify = progress::Control::new("Testing", 150_021, 3);
            progress::run(verify.clone(), || test(&path, "")).unwrap();
            assert_eq!((verify.snapshot().done, verify.snapshot().finished), (150_021, 3));
            let cancel = progress::Control::new("Cancelled", 0, 0);
            cancel.cancel.cancel();
            assert!(progress::run(cancel, || extract(&path, &f.0.join("cancelled"), &[], "")).is_err());
            if mode == "bridge" {
                // Break the ISO root record without changing the UDF recognition sequence.
                let mut bytes = std::fs::read(&path).unwrap();
                bytes[16 * 2048 + 156..16 * 2048 + 190].fill(0);
                std::fs::write(&path, bytes).unwrap();
                assert_eq!(list(&path, "").unwrap().len(), listing.len());
            }
        }
        let corrupt = f.0.join("corrupt.iso");
        let mut bytes = vec![0; 40 * 2048];
        bytes[17 * 2048 + 1..17 * 2048 + 6].copy_from_slice(b"NSR02");
        std::fs::write(&corrupt, bytes).unwrap();
        assert!(list(&corrupt, "").err().unwrap().contains("UDF"));
    }

    fn builder() -> rars::Builder {
        let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50).store(true);
        b.add_bytes(b"before.bin".to_vec(), b"unrelated-before-payload".repeat(4096), None, None).unwrap();
        b.add_bytes(b"docs/readme.txt".to_vec(), b"Only this file should be read.".to_vec(), None, None).unwrap();
        b.add_bytes(b"docs/notes.txt".to_vec(), b"Another selected document.".to_vec(), None, None).unwrap();
        b.add_bytes(b"after.bin".to_vec(), b"unrelated-after-payload".repeat(4096), None, None).unwrap();
        b
    }

    fn damage_payload(path: &Path, marker: &[u8]) -> bool {
        let mut bytes = std::fs::read(path).unwrap();
        let Some(offset) = bytes.windows(marker.len()).position(|w| w == marker) else { return false };
        bytes[offset] ^= 1;
        std::fs::write(path, bytes).unwrap();
        true
    }

    #[test]
    fn progress_tracks_real_bytes_and_files_across_archive_formats() {
        let f = Fixture::new();
        let src = f.0.join("source");
        std::fs::create_dir_all(src.join("docs")).unwrap();
        std::fs::write(src.join("docs/readme.txt"), b"readme").unwrap();
        std::fs::write(src.join("movie.mp4"), vec![42; 150_000]).unwrap();
        std::fs::write(src.join("empty.txt"), b"").unwrap();
        let total = 150_006;
        for fmt in OutFmt::ALL {
            let path = f.0.join(format!("sample.{}", fmt.ext()));
            pack(&src, &path, fmt, "").unwrap();
            let dest = f.0.join(format!("out-{}", fmt.ext()));
            std::fs::create_dir_all(&dest).unwrap();
            std::fs::write(dest.join("unrelated-existing.bin"), vec![0; 4096]).unwrap();
            let c = progress::Control::new("Extracting", total, 3);
            progress::run(c.clone(), || extract(&path, &dest, &[], "")).unwrap();
            let s = c.snapshot();
            assert_eq!((s.done, s.finished), (total, 3), "{}", fmt.label());
            assert_eq!(std::fs::read(dest.join("movie.mp4")).unwrap(), vec![42; 150_000]);
            let c = progress::Control::new("Testing", total, 3);
            progress::run(c.clone(), || test(&path, "")).unwrap();
            assert_eq!((c.snapshot().done, c.snapshot().finished), (total, 3), "test {}", fmt.label());
            let c = progress::Control::new("Previewing", 6, 1);
            let bytes = progress::run(c.clone(), || read_entry(&path, "docs/readme.txt", "")).unwrap();
            assert_eq!(bytes, b"readme");
            assert_eq!((c.snapshot().done, c.snapshot().finished), (6, 1), "preview {}", fmt.label());
            let c = progress::Control::new("Cancelled", total, 3);
            c.cancel.cancel();
            let cancelled_dest = f.0.join(format!("cancel-{}", fmt.ext()));
            assert!(progress::run(c, || extract(&path, &cancelled_dest, &[], "")).is_err());
            assert!(!cancelled_dest.exists());
        }
    }

    #[test]
    fn cancelled_conversion_and_edit_preserve_existing_archives() {
        let f = Fixture::new();
        let path = f.0.join("sample.rar");
        builder().write_to_path(&path, None).unwrap();
        let original = std::fs::read(&path).unwrap();
        let dest = f.0.join("existing.zip");
        std::fs::write(&dest, b"existing destination").unwrap();
        let c = progress::Control::new("Converting", 0, 0);
        c.cancel.cancel();
        assert!(progress::run(c.clone(), || convert(&path, "", &dest, OutFmt::Zip)).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"existing destination");
        assert!(progress::run(c, || rename_entry(&path, "before.bin", "renamed.bin", "")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }

    #[test]
    fn split_progress_counts_parts_without_buffering_the_whole_part() {
        let f = Fixture::new();
        let path = f.0.join("large.bin");
        let bytes = vec![47; 1_100_000];
        std::fs::write(&path, &bytes).unwrap();
        let c = progress::Control::new("Splitting", 0, 0);
        assert_eq!(progress::run(c.clone(), || split(&path, 1)).unwrap(), 2);
        assert_eq!((c.snapshot().done, c.snapshot().finished, c.snapshot().files), (1_100_000, 2, 2));
        let mut joined = std::fs::read(f.0.join("large.bin.001")).unwrap();
        joined.extend(std::fs::read(f.0.join("large.bin.002")).unwrap());
        assert_eq!(joined, bytes);
    }

    #[test]
    fn selected_rar_ignores_damaged_neighbors_and_extracts_only_the_file() {
        let f = Fixture::new();
        let path = f.0.join("sample.rar");
        builder().write_to_path(&path, None).unwrap();
        assert!(damage_payload(&path, b"unrelated-before-payload"));
        assert!(damage_payload(&path, b"unrelated-after-payload"));
        assert_eq!(read_entry(&path, "docs/readme.txt", "").unwrap(), b"Only this file should be read.");
        let dest = f.0.join("out");
        extract(&path, &dest, &["docs/readme.txt".into()], "").unwrap();
        assert_eq!(std::fs::read(dest.join("docs/readme.txt")).unwrap(), b"Only this file should be read.");
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(dest.join("docs")).unwrap().count(), 1);
        let folder_dest = f.0.join("folder-out");
        extract(&path, &folder_dest, &["docs".into()], "").unwrap();
        assert_eq!(std::fs::read(folder_dest.join("docs/notes.txt")).unwrap(), b"Another selected document.");
        assert_eq!(std::fs::read_dir(folder_dest.join("docs")).unwrap().count(), 2);
        assert!(!folder_dest.join("before.bin").exists());
        assert!(!folder_dest.join("after.bin").exists());
        assert!(test(&path, "").is_err());
        assert!(read_entry(&path, "missing.txt", "").is_err());
    }

    #[test]
    fn selected_multipart_rar_uses_nonstandard_part_names_without_decoding_other_files() {
        let f = Fixture::new();
        let parts = builder().volume_size(Some(16384)).build_volumes(None).unwrap();
        assert!(parts.len() > 2);
        let paths: Vec<_> = parts.iter().enumerate().map(|(i, bytes)| {
            let path = f.0.join(format!("course.part{}_Downloadly.ir.rar", i + 1));
            std::fs::write(&path, bytes).unwrap();
            path
        }).collect();
        assert!(damage_payload(&paths[0], b"unrelated-before-payload"));
        let last = paths.last().unwrap();
        let c = progress::Control::new("Previewing", 30, 1);
        assert_eq!(progress::run(c.clone(), || read_entry(last, "docs/readme.txt", "")).unwrap(), b"Only this file should be read.");
        assert_eq!((c.snapshot().done, c.snapshot().finished), (b"Only this file should be read.".len() as u64, 1));
        let dest = f.0.join("out");
        extract(last, &dest, &["docs/readme.txt".into()], "").unwrap();
        assert_eq!(std::fs::read(dest.join("docs/readme.txt")).unwrap(), b"Only this file should be read.");
        assert!(!dest.join("before.bin").exists());
        assert!(!dest.join("after.bin").exists());
    }

    #[test]
    fn selected_solid_rar_preserves_required_history() {
        let f = Fixture::new();
        let path = f.0.join("solid.rar");
        builder().store(false).solid(true).write_to_path(&path, None).unwrap();
        assert_eq!(read_entry(&path, "docs/readme.txt", "").unwrap(), b"Only this file should be read.");
        let dest = f.0.join("out");
        extract(&path, &dest, &["docs".into()], "").unwrap();
        assert_eq!(std::fs::read(dest.join("docs/readme.txt")).unwrap(), b"Only this file should be read.");
        assert!(!dest.join("before.bin").exists());
        assert!(!dest.join("after.bin").exists());
    }

    #[test]
    fn selected_rar_reports_wrong_password_and_corrupt_selected_data() {
        let f = Fixture::new();
        let encrypted = f.0.join("encrypted.rar");
        builder().password(Some(b"secret".to_vec())).write_to_path(&encrypted, None).unwrap();
        assert!(read_entry(&encrypted, "docs/readme.txt", "wrong").is_err());
        assert_eq!(read_entry(&encrypted, "docs/readme.txt", "secret").unwrap(), b"Only this file should be read.");
        let plain = f.0.join("plain.rar");
        builder().write_to_path(&plain, None).unwrap();
        assert!(damage_payload(&plain, b"Only this file should be read."));
        let dest = f.0.join("out");
        assert!(extract(&plain, &dest, &["docs/readme.txt".into()], "").is_err());
        assert!(!dest.join("docs/readme.txt").exists());
    }
}









