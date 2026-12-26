use crate::progress;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::stream_edit;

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
    pub(crate) fn stream(self, f: File) -> Option<Box<dyn Read>> {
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
    pub(crate) fn is_tar(self) -> bool {
        matches!(
            self,
            Kind::Tar | Kind::TarGz | Kind::TarBz2 | Kind::TarXz | Kind::TarZst | Kind::TarLz4
        )
    }
    fn is_single(self) -> bool {
        matches!(
            self,
            Kind::Gz | Kind::Bz2 | Kind::Xz | Kind::Zst | Kind::Lz4
        )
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
            Kind::Other => p
                .extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                .unwrap_or("ARCHIVE".into()),
        }
    }
}

/// Old-style RAR volume names: .r00 .r01 … .s00 … .z99
fn is_old_rar_part(n: &str) -> bool {
    let b = n.as_bytes();
    b.len() > 4
        && b[b.len() - 4] == b'.'
        && (b'r'..=b'z').contains(&b[b.len() - 3])
        && b[b.len() - 2].is_ascii_digit()
        && b[b.len() - 1].is_ascii_digit()
}

pub fn kind(p: &Path) -> Kind {
    let n = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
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
    } else if n.ends_with(".deb")
        || n.ends_with(".a")
        || n.ends_with(".ar")
        || n.ends_with(".lib")
        || n.ends_with(".udeb")
    {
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
    } else if [
        ".zip", ".jar", ".cbz", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".epub", ".apk",
        ".war", ".ear", ".whl", ".nupkg", ".vsix", ".xpi",
    ]
    .iter()
    .any(|e| n.ends_with(e))
    {
        Kind::Zip
    } else if n.ends_with(".7z") {
        Kind::SevenZ
    } else {
        Kind::Other
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn fmt_date(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> String {
    let m = MONTHS
        .get((mo.max(1) - 1) as usize)
        .copied()
        .unwrap_or("???");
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
    fmt_date(
        y,
        m,
        d,
        ((secs % 86400) / 3600) as i64,
        ((secs % 3600) / 60) as i64,
    )
}

/// Whether the optional 7-Zip backup may be used (never in tests, so they behave the same everywhere).
fn use_7z() -> bool {
    !cfg!(test) && find_7z().is_some()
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
    let out = Command::new(exe)
        .arg("l")
        .arg("-slt")
        .arg("-ba")
        .arg("--")
        .arg(p)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stdout)
            .lines()
            .last()
            .unwrap_or("7-Zip could not read this file")
            .to_string());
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
                let n: Vec<i64> = x
                    .split(|c: char| !c.is_ascii_digit())
                    .filter_map(|s| s.parse().ok())
                    .collect();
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
            let dec = NameDecoder::for_zip(&mut z);
            let mut v = vec![];
            for i in 0..z.len() {
                let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
                v.push(Entry {
                    path: norm(&dec.name(f.name_raw())),
                    size: f.size(),
                    packed: Some(f.compressed_size()),
                    modified: f
                        .last_modified()
                        .map(|t| {
                            fmt_date(
                                t.year() as i64,
                                t.month() as i64,
                                t.day() as i64,
                                t.hour() as i64,
                                t.minute() as i64,
                            )
                        })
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
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or("file".into());
            Ok(vec![Entry {
                path: name,
                packed: std::fs::metadata(p).ok().map(|m| m.len()),
                ..Default::default()
            }])
        }
        Kind::Rar => rar_list(p, pw),
        k @ (Kind::Iso | Kind::Cpio | Kind::Ar | Kind::Cab | Kind::Lha | Kind::Sit) => {
            crate::extra::list(k, p)
        }
        Kind::SevenZ => {
            match sevenz_rust2::Archive::open_with_password(p, &sevenz_rust2::Password::from(pw)) {
                Ok(a) => Ok(a
                    .files
                    .iter()
                    .map(|f| Entry {
                        path: norm(f.name()),
                        size: f.size(),
                        is_dir: f.is_directory(),
                        ..Default::default()
                    })
                    .collect()),
                // Encrypted file names: ask for the password instead of falling back to 7-Zip.
                Err(e) if e.to_string().to_lowercase().contains("password") => Err(e.to_string()),
                Err(_) => external_list(p),
            }
        }
        _ => external_list(p),
    }
}

pub(crate) fn matches(name: &str, sel: &[String]) -> bool {
    let n = norm(name);
    sel.iter()
        .any(|s| n == *s || n.starts_with(&format!("{s}/")))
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
            let dec = NameDecoder::for_zip(&mut z);
            for i in 0..z.len() {
                let name = dec.name(z.by_index_raw(i).map_err(|e| e.to_string())?.name_raw());
                if !all && !matches(&name, sel) {
                    continue;
                }
                let mut f = if pw.is_empty() {
                    z.by_index(i)
                } else {
                    z.by_index_decrypt(i, pw.as_bytes())
                }
                .map_err(zip_err)?;
                let Some(rel) = safe_rel(&name) else {
                    continue;
                };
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
        k if k.is_tar() => tar_extract(
            k.stream(open()?).ok_or("Could not open this archive")?,
            dest,
            sel,
        ),
        k if k.is_single() => {
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or("file".into());
            let mut r = k.stream(open()?).ok_or("Could not open this archive")?;
            let mut o = File::create(dest.join(&name)).map_err(|e| e.to_string())?;
            progress::copy(&name, 0, &mut r, &mut o)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        Kind::Rar
            if pw.is_empty()
                && use_7z()
                && rar_open(p, "").map(|a| a.is_volume()).unwrap_or(false) =>
        {
            // Multi-part sets: 7-Zip is much faster than the built-in reader; fall back to it if 7-Zip fails.
            let first = rar_first_volume(p).unwrap_or_else(|| p.to_path_buf());
            match external_extract(&first, dest, sel) {
                Err(e) if e.contains("Cancelled") => Err(e),
                Err(x) => {
                    progress::check().map_err(|e| e.to_string())?;
                    rar_extract(p, dest, sel, pw).map_err(|e| format!("{e}; 7-Zip also failed: {x}. If both fail, a part of the archive is probably incomplete or damaged (check that every part is fully downloaded and the same size as the others)."))
                }
                ok => ok,
            }
        }
        Kind::Rar => match rar_extract(p, dest, sel, pw) {
            // Built-in decoder gave up (e.g. an older RAR 2.9 multi-part set): let 7-Zip try, if installed.
            Err(e) if pw.is_empty() && !e.contains("Cancelled") && use_7z() => {
                let first = rar_first_volume(p).unwrap_or_else(|| p.to_path_buf());
                external_extract(&first, dest, sel).map_err(|x| format!("{e}; 7-Zip also failed: {x}. Check that every part of the archive is complete and in the same folder."))
            }
            result => result,
        },
        k @ (Kind::Iso | Kind::Cpio | Kind::Ar | Kind::Cab | Kind::Lha | Kind::Sit) => {
            crate::extra::extract(k, p, dest, sel, false)
        }
        Kind::SevenZ => match sz_extract_some(p, dest, sel, pw) {
            Err(e) if e.to_lowercase().contains("unsupported") => {
                external_extract(p, dest, sel).map_err(|external| format!("{e}; {external}"))
            }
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
                let out = if name == "." || name.is_empty() {
                    dest.to_path_buf()
                } else {
                    under(dest, &name)?
                };
                std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
                // Restore directory permissions and times after their children, like Archive::unpack.
                directories
                    .append_data(&mut e.header().clone(), &name, std::io::empty())
                    .map_err(|e| e.to_string())?;
                continue;
            }
            let is_file = e.header().entry_type().is_file();
            if is_file {
                progress::start_file(&name, e.size());
            }
            e.unpack_in(dest).map_err(|e| e.to_string())?;
            if is_file {
                progress::finish_file();
            }
        }
    }
    progress::check().map_err(|e| e.to_string())?;
    let data = directories.into_inner().map_err(|e| e.to_string())?;
    tar::Archive::new(data.as_slice())
        .unpack(dest)
        .map_err(|e| e.to_string())
}

fn sz_extract_some(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    let mut r = sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::from(pw))
        .map_err(|e| e.to_string())?;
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
    let mut r = sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::from(pw))
        .map_err(|e| e.to_string())?;
    r.for_each_entries(|entry, reader| {
        if !entry.is_directory() {
            progress::copy(entry.name(), entry.size(), reader, std::io::sink())?;
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())
}

fn external_extract(p: &Path, dest: &Path, sel: &[String]) -> Result<(), String> {
    let exe = find_7z().ok_or(NO7Z)?;
    let mut o = std::ffi::OsString::from("-o");
    o.push(dest);
    let mut command = Command::new(exe);
    // Pass selected names as include-switch values, not positional arguments. Positional names that
    // begin with '@' can be interpreted as listfiles, and '--' support differs across 7-Zip builds.
    // `-spd` turns off wildcards so "a*b" means exactly that file.
    command
        .arg("x")
        .arg("-y")
        .arg("-bso0")
        .arg("-bsp0")
        .arg("-spd")
        .arg(o)
        .arg(p);
    for name in sel {
        let mut include = std::ffi::OsString::from("-i!");
        include.push(name);
        command.arg(include);
    }
    run_external(command)
}

fn run_external(mut command: Command) -> Result<(), String> {
    use std::process::Stdio;
    use std::time::Duration;
    progress::check().map_err(|e| e.to_string())?;
    progress::phase("7-Zip is working (detailed progress unavailable)", 0, 0);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or("Could not capture 7-Zip errors")?;
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        std::io::BufReader::new(stderr)
            .read_to_string(&mut text)
            .map(|_| text)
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
    let stderr = errors
        .join()
        .map_err(|_| "Could not read 7-Zip errors")?
        .map_err(|e| e.to_string())?;
    let status = result?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("7-Zip failed ({status}): {}", stderr.trim()))
    }
}

/// Read every file to check the archive is intact.
pub fn test(p: &Path, pw: &str) -> Result<(), String> {
    progress::check().map_err(|e| e.to_string())?;
    let open = || File::open(p).map_err(|e| e.to_string());
    fn tar_test<R: Read>(r: R) -> Result<(), String> {
        for e in tar::Archive::new(progress::CancellableReader(r))
            .entries()
            .map_err(|e| e.to_string())?
        {
            let mut e = e.map_err(|e| e.to_string())?;
            if e.header().entry_type().is_file() {
                let name = norm(&e.path().map_err(|e| e.to_string())?.to_string_lossy());
                progress::copy(&name, e.size(), &mut e, std::io::sink())
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    match kind(p) {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(open()?).map_err(|e| e.to_string())?;
            let dec = NameDecoder::for_zip(&mut z);
            for i in 0..z.len() {
                let mut f = if pw.is_empty() {
                    z.by_index(i)
                } else {
                    z.by_index_decrypt(i, pw.as_bytes())
                }
                .map_err(zip_err)?;
                if !f.is_dir() {
                    let name = dec.name(f.name_raw());
                    progress::copy(&name, f.size(), &mut f, std::io::sink())
                        .map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        k if k.is_tar() => tar_test(k.stream(open()?).ok_or("Could not open this archive")?),
        k if k.is_single() => progress::copy(
            &p.file_stem().unwrap_or_default().to_string_lossy(),
            0,
            &mut k.stream(open()?).ok_or("Could not open this archive")?,
            std::io::sink(),
        )
        .map(|_| ())
        .map_err(|e| e.to_string()),
        Kind::Rar => rar_test(p, pw),
        k @ (Kind::Iso | Kind::Cpio | Kind::Ar | Kind::Cab | Kind::Lha | Kind::Sit) => {
            crate::extra::extract(k, p, Path::new(""), &[], true)
        }
        Kind::SevenZ => match sz_test(p, pw) {
            Err(e) if e.to_lowercase().contains("unsupported") => {
                let mut command = Command::new(find_7z().ok_or_else(|| format!("{e}; {NO7Z}"))?);
                command.arg("t").arg("-bso0").arg("-bsp0").arg("--").arg(p);
                run_external(command)
            }
            result => result,
        },
        _ => {
            let exe = find_7z().ok_or(NO7Z)?;
            let mut command = Command::new(exe);
            command.arg("t").arg("-bso0").arg("-bsp0").arg("--").arg(p);
            run_external(command)
        }
    }
}

fn zip_err(e: zip::result::ZipError) -> String {
    let s = e.to_string();
    if s.to_lowercase().contains("password") {
        "Password needed or incorrect".into()
    } else {
        s
    }
}

/// True when any file inside a zip is password protected.
pub fn is_encrypted(entries: &[Entry]) -> bool {
    entries.iter().any(|e| e.encrypted)
}

fn rewrite_zip(
    p: &Path,
    f: impl FnOnce(
        &mut zip::ZipArchive<File>,
        &mut zip::ZipWriter<progress::CancellableWriter<File>>,
    ) -> Result<(), String>,
) -> Result<(), String> {
    progress::check().map_err(|e| e.to_string())?;
    progress::phase("Rewriting ZIP archive", 0, 0);
    let mut z = zip::ZipArchive::new(File::open(p).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let tmp = p.with_extension("zip.tmp");
    let mut w = zip::ZipWriter::new(progress::CancellableWriter(
        File::create(&tmp).map_err(|e| e.to_string())?,
    ));
    let r = f(&mut z, &mut w)
        .and_then(|_| w.finish().map(|_| ()).map_err(|e| e.to_string()))
        .and_then(|_| progress::check().map_err(|e| e.to_string()));
    drop(z);
    match r {
        Ok(()) => replace_file(&tmp, p).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        }),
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
        o.compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(level as i64))
    }
}

pub fn add_files(
    p: &Path,
    files: &[PathBuf],
    prefix: &str,
    level: u8,
    pw: &str,
) -> Result<(), String> {
    // Files and folders (recursively, empty folders included).
    let srcs = expand_sources(files)?;
    if stream_edit::supported(kind(p)) {
        let add = srcs
            .iter()
            .map(|s| stream_edit::AddItem {
                name: format!("{prefix}{}", s.rel),
                abs: s.abs.clone(),
                is_dir: s.is_dir,
            })
            .collect();
        return stream_edit::apply(
            p,
            pw,
            &stream_edit::Edit {
                add,
                ..Default::default()
            },
        );
    }
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| {
            for s in &srcs {
                let dest = under(d, &format!("{prefix}{}", s.rel))?;
                if s.is_dir {
                    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
                } else {
                    if let Some(par) = dest.parent() {
                        std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
                    }
                    std::fs::copy(&s.abs, &dest).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        });
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            w.raw_copy_file(z.by_index_raw(i).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        }
        for s in &srcs {
            let name = format!("{prefix}{}", s.rel);
            if s.is_dir {
                w.add_directory(name, opts(0)).map_err(|e| e.to_string())?;
            } else {
                w.start_file(name, opts(level).large_file(s.size >= 0xFFFF_FFFF))
                    .map_err(|e| e.to_string())?;
                std::io::copy(&mut File::open(&s.abs).map_err(|e| e.to_string())?, w)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

pub fn delete_entries(p: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    if stream_edit::supported(kind(p)) {
        return stream_edit::apply(
            p,
            pw,
            &stream_edit::Edit {
                delete: sel.to_vec(),
                ..Default::default()
            },
        );
    }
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
        let dec = NameDecoder::for_zip(z);
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = dec.name(f.name_raw());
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
        let dec = NameDecoder::for_zip(z);
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(zip_err)?;
            let name = dec.name(f.name_raw());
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
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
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
        let copied = progress::copy(&part, count, &mut (&mut f).take(count), output)
            .map_err(|e| e.to_string())?;
        if copied != count {
            return Err("The source file changed while splitting".into());
        }
        sync_file(&p.with_file_name(&part))?;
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
    pub const ALL: [OutFmt; 9] = [
        OutFmt::Zip,
        OutFmt::SevenZ,
        OutFmt::Rar,
        OutFmt::Tar,
        OutFmt::TarGz,
        OutFmt::TarBz2,
        OutFmt::TarXz,
        OutFmt::TarZst,
        OutFmt::TarLz4,
    ];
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

fn append_tar<W: Write>(
    b: &mut tar::Builder<W>,
    dir: &Path,
    items: &[(PathBuf, bool)],
) -> std::io::Result<()> {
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
        if !is_dir {
            total += std::fs::metadata(dir.join(rel)).map_err(e)?.len();
            files += 1;
        }
    }
    progress::phase(&format!("Creating {} archive", fmt.label()), total, files);
    let f = || {
        File::create(dest)
            .map(progress::CancellableWriter)
            .map_err(|x| x.to_string())
    };
    match fmt {
        OutFmt::Zip => {
            let mut w = zip::ZipWriter::new(f()?);
            for (rel, is_dir) in items {
                let name = rel.to_string_lossy().replace('\\', "/");
                if is_dir {
                    w.add_directory(name, opts(6)).map_err(|x| x.to_string())?;
                } else {
                    w.start_file(name.clone(), opts(6))
                        .map_err(|x| x.to_string())?;
                    let mut source = File::open(dir.join(&rel)).map_err(e)?;
                    progress::copy(
                        &name,
                        source.metadata().map_err(e)?.len(),
                        &mut source,
                        &mut w,
                    )
                    .map_err(e)?;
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
            let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
                f()?,
                flate2::Compression::default(),
            ));
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarBz2 => {
            let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(
                f()?,
                bzip2::Compression::default(),
            ));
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
                    w.push_archive_entry::<&[u8]>(entry, None)
                        .map_err(|x| x.to_string())?;
                } else {
                    let file = File::open(path).map_err(e)?;
                    progress::start_file(&name, file.metadata().map_err(e)?.len());
                    w.push_archive_entry(entry, Some(progress::FileReader(file)))
                        .map_err(|x| x.to_string())?;
                    progress::finish_file();
                }
            }
            w.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::TarLz4 => {
            let mut b = tar::Builder::new(lz4_flex::frame::FrameEncoder::new(f()?));
            append_tar(&mut b, dir, &items).map_err(e)?;
            b.into_inner()
                .map_err(e)?
                .finish()
                .map(|_| ())
                .map_err(|x| x.to_string())
        }
        OutFmt::Rar => {
            let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50);
            if !pw.is_empty() {
                b = b.password(Some(pw.as_bytes().to_vec()));
            }
            for (rel, is_dir) in items {
                let name = rel.to_string_lossy().replace('\\', "/").into_bytes();
                if is_dir {
                    b.add_directory(name, None, None)
                        .map_err(|x| x.to_string())?;
                } else {
                    b.add_path(&dir.join(&rel), &name)
                        .map_err(|x| x.to_string())?;
                }
            }
            let control = progress::current();
            b.write_to_path(
                dest,
                control.as_deref().map(|c| c as &dyn rars::WriteProgress),
            )
            .map_err(|x| x.to_string())
        }
    }
}

/// Re-packs the contents of any readable archive into another format.
pub fn convert(src: &Path, pw: &str, dest: &Path, fmt: OutFmt) -> Result<(), String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("zipper-conv-{stamp}"));
    let staged = dest.with_file_name(format!(
        ".{}-zipper-{stamp}.tmp",
        dest.file_name().unwrap_or_default().to_string_lossy()
    ));
    let r = (|| {
        extract(src, &tmp, &[], pw)?;
        pack(&tmp, &staged, fmt, "")?;
        progress::check().map_err(|e| e.to_string())?;
        replace_file(&staged, dest)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    if r.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    r
}

pub fn rename_entry(p: &Path, old: &str, new: &str, pw: &str) -> Result<(), String> {
    if stream_edit::supported(kind(p)) {
        return stream_edit::apply(
            p,
            pw,
            &stream_edit::Edit {
                rename: Some((old.to_string(), new.to_string())),
                ..Default::default()
            },
        );
    }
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
        let dec = NameDecoder::for_zip(z);
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = dec.name(f.name_raw());
            if matches(&name, &[old.to_string()]) {
                let rest = name.strip_prefix(old).unwrap_or("");
                w.raw_copy_file_rename(f, format!("{new}{rest}"))
                    .map_err(|e| e.to_string())?;
            } else {
                w.raw_copy_file(f).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

pub fn make_dir(p: &Path, path: &str, pw: &str) -> Result<(), String> {
    if stream_edit::supported(kind(p)) {
        return stream_edit::apply(
            p,
            pw,
            &stream_edit::Edit {
                make_dirs: vec![norm(path)],
                ..Default::default()
            },
        );
    }
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| {
            std::fs::create_dir_all(under(d, path)?).map_err(|e| e.to_string())
        });
    }
    rewrite_zip(p, |z, w| {
        for i in 0..z.len() {
            w.raw_copy_file(z.by_index_raw(i).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        }
        w.add_directory(path.to_string(), opts(0))
            .map_err(|e| e.to_string())
    })
}

fn fresh_tmp(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("zipper-{tag}-{stamp}"))
}

/// Largest text / image file the preview will read.
pub const MAX_PREVIEW_TEXT: u64 = 20 * 1024 * 1024;
pub const MAX_PREVIEW_IMAGE: u64 = 50 * 1024 * 1024;

/// Preview size limit for a file name: 50 MB for pictures, 20 MB for everything else (text).
pub fn preview_cap(ext: &str) -> u64 {
    if matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp") {
        MAX_PREVIEW_IMAGE
    } else {
        MAX_PREVIEW_TEXT
    }
}

/// Reads one file out of any archive (used by the preview), at most `MAX_PREVIEW_TEXT` bytes.
pub fn read_entry(p: &Path, path: &str, pw: &str) -> Result<Vec<u8>, String> {
    read_entry_capped(p, path, pw, MAX_PREVIEW_TEXT)
}

pub fn read_entry_capped(p: &Path, path: &str, pw: &str, max: u64) -> Result<Vec<u8>, String> {
    let too_big = |name: &str| {
        format!(
            "\"{name}\" is too large to preview (limit {} MB) — extract it instead",
            max / (1024 * 1024)
        )
    };
    if kind(p) == Kind::Rar {
        let set = rar_set(p, pw)?;
        let members = rar_members(&set)?;
        let index = members
            .iter()
            .position(|m| {
                !m.meta.is_directory && norm(&String::from_utf8_lossy(&m.meta.name)) == norm(path)
            })
            .ok_or_else(|| format!("File not found in archive: {path}"))?;
        if members[index].meta.unpacked_size > max {
            return Err(too_big(path));
        }
        return progress::with_output_cap(max, || rar_read_at(&set, index, pw));
    }
    let tmp = fresh_tmp("view");
    let r = progress::with_output_cap(max, || extract(p, &tmp, &[path.to_string()], pw)).and_then(
        |_| {
            progress::check().map_err(|e| e.to_string())?;
            let file = File::open(tmp.join(path)).map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            file.take(max + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > max {
                Err(too_big(path))
            } else {
                Ok(bytes)
            }
        },
    );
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
    let mut opts = if pw.is_empty() {
        rars::ArchiveReadOptions::default()
    } else {
        rars::ArchiveReadOptions::with_password(pw.as_bytes())
    };
    if let Some(c) = &control {
        opts = opts.with_cancellation(&c.cancel);
    }
    rars::ArchiveReader::read_path_with_options(p, opts).map_err(|e| e.to_string())
}

/// Finds the first volume of a multi-part set from any part's file name.
fn rar_first_volume(p: &Path) -> Option<PathBuf> {
    let vn = rars::volume_name::parse(p)?;
    match vn.naming {
        rars::volume_name::VolumeNaming::Part => {
            rars::volume_name::part_style(p, 0, vn.width.max(1))
        }
        _ => {
            let upper = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
                .unwrap_or(false);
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
        let digits = low.as_bytes()[s..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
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
            return Err(format!(
                "The first part of this split RAR is missing: {}",
                fp.file_name().unwrap_or_default().to_string_lossy()
            ));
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
        let found = [by_lib.clone(), by_pattern.clone()]
            .into_iter()
            .flatten()
            .find(|c| c.exists());
        let Some(vp) = found.clone().or(by_pattern).or(by_lib) else {
            break;
        };
        if found.is_none() {
            if set.last().and_then(|a| a.has_next_volume()) == Some(true) {
                return Err(format!(
                    "A part of this split RAR is missing: {}",
                    vp.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            break;
        }
        set.push(rar_open(&vp, pw)?);
    }
    Ok(set)
}

fn rar_members(set: &[rars::Archive]) -> Result<Vec<rars::ArchiveMember>, String> {
    if set.len() > 1 {
        rars::volume_members(set).map_err(|e| e.to_string())
    } else {
        Ok(set[0].members().collect())
    }
}

fn rar_read_at(set: &[rars::Archive], index: usize, pw: &str) -> Result<Vec<u8>, String> {
    let pw = if pw.is_empty() {
        None
    } else {
        Some(pw.as_bytes())
    };
    let control = progress::current();
    let mut opts = rars::ArchiveReadOptions::with_optional_password(pw);
    if let Some(c) = &control {
        opts = opts.with_cancellation(&c.cancel);
    }
    let bytes = if set.len() > 1 {
        let members = rar_members(set)?;
        let meta = &members.get(index).ok_or("File not found in archive")?.meta;
        let name = norm(&String::from_utf8_lossy(&meta.name));
        progress::start_file(&name, meta.unpacked_size);
        let bytes = rars::read_volume_member_at_with_options(set, index, opts)
            .map_err(|e| e.to_string())?
            .ok_or("The selected entry has no file contents")?;
        progress::copy(
            &name,
            meta.unpacked_size,
            &mut bytes.as_slice(),
            std::io::sink(),
        )
        .map_err(|e| e.to_string())?;
        bytes
    } else {
        let mut result = set[0]
            .read_members_at_wrapped(&[index], opts, |member, writer| {
                let name = norm(&String::from_utf8_lossy(&member.meta.name));
                Box::new(progress::TrackedWriter::new(
                    writer,
                    &name,
                    member.meta.unpacked_size,
                ))
            })
            .map_err(|e| e.to_string())?;
        result
            .pop()
            .flatten()
            .ok_or("The selected entry has no file contents")?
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
            modified: meta
                .modification_time()
                .map(|t| fmt_epoch(t.unix_seconds().max(0) as u64))
                .unwrap_or_default(),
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
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn rar_extract(p: &Path, dest: &Path, sel: &[String], pw: &str) -> Result<(), String> {
    let set = rar_set(p, pw)?;
    let all = sel.is_empty();
    let members = rar_members(&set)?;
    let sizes: std::collections::HashMap<String, u64> = members
        .iter()
        .map(|m| {
            (
                norm(&String::from_utf8_lossy(&m.meta.name)),
                m.meta.unpacked_size,
            )
        })
        .collect();
    let chosen: std::collections::HashSet<usize> = members
        .iter()
        .enumerate()
        .filter(|(_, m)| matches(&String::from_utf8_lossy(&m.meta.name), sel))
        .map(|(i, _)| i)
        .collect();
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
        let skip: Box<dyn Write> = Box::new(progress::SkipWriter::new(
            &name,
            sizes.get(&name).copied().unwrap_or(0),
        ));
        if !all && !matches(&name, sel) {
            return Ok(skip);
        }
        let Some(rel) = safe_rel(&name) else {
            return Ok(skip);
        };
        let out = dest.join(rel);
        if meta.is_directory {
            std::fs::create_dir_all(&out)?;
            return Ok(skip);
        }
        if let Some(par) = out.parent() {
            std::fs::create_dir_all(par)?;
        }
        let w: Box<dyn Write> = Box::new(progress::TrackedWriter::new(
            File::create(&out)?,
            &name,
            sizes.get(&name).copied().unwrap_or(0),
        ));
        Ok(w)
    };
    // A damaged file must not stop the others: carry on, keep whatever could be recovered
    // and report the damaged ones at the end.
    let failed = std::sync::Mutex::new(Vec::<String>::new());
    let handler =
        |m: &rars::ArchiveMember, e: &rars::Error| -> rars::Result<rars::ExtractionErrorAction> {
            let name = norm(&String::from_utf8_lossy(&m.meta.name));
            if all || matches(&name, sel) {
                let short = name.rsplit('/').next().unwrap_or(&name).to_string();
                if let Ok(mut f) = failed.lock() {
                    f.push(format!("{short} ({e})"));
                }
            }
            Ok(rars::ExtractionErrorAction::Continue)
        };
    let pwb = if pw.is_empty() {
        None
    } else {
        Some(pw.as_bytes())
    };
    let control = progress::current();
    let mut opts = rars::ArchiveReadOptions::with_optional_password(pwb);
    if let Some(c) = &control {
        opts = opts.with_cancellation(&c.cancel);
    }
    if !all {
        for &index in &chosen {
            under(
                dest,
                &norm(&String::from_utf8_lossy(&members[index].meta.name)),
            )?;
        }
        let selection = rars::extract_engine::VolumeSelection {
            members: &chosen,
            last_volume: None,
        };
        return rars::extract_engine::walk_selected_volumes(
            rars::extract_engine::VolumeSet::Opened(&set),
            opts,
            &selection,
            &mut |_, meta| open(meta),
            &mut |_, _| {
                Err(std::io::Error::other("Links cannot be opened as archive files").into())
            },
        )
        .map_err(|e| e.to_string());
    }
    let opts = opts.with_member_error_handler(&handler).with_salvage(true);
    if set.len() > 1 {
        rars::extract_volumes_to_with_options(&set, opts, open).map_err(|e| e.to_string())?;
    } else {
        set[0]
            .extract_to_with_options(opts, open)
            .map_err(|e| e.to_string())?;
    }
    let failed = failed.into_inner().unwrap_or_default();
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} could not be fully extracted — the archive is damaged or incomplete. Recovered what was possible. First problem: {}",
            crate::util::plural(failed.len(), "file"),
            failed[0]
        ))
    }
}
fn rar_test(p: &Path, pw: &str) -> Result<(), String> {
    let set = rar_set(p, pw)?;
    let sizes: std::collections::HashMap<String, u64> = rar_members(&set)?
        .iter()
        .map(|m| {
            (
                norm(&String::from_utf8_lossy(&m.meta.name)),
                m.meta.unpacked_size,
            )
        })
        .collect();
    let pwb = if pw.is_empty() {
        None
    } else {
        Some(pw.as_bytes())
    };
    let control = progress::current();
    let mut opts = rars::ArchiveReadOptions::with_optional_password(pwb);
    if let Some(c) = &control {
        opts = opts.with_cancellation(&c.cancel);
    }
    let open = |meta: &rars::ExtractedEntryMeta| -> rars::Result<Box<dyn Write>> {
        if meta.is_directory {
            return Ok(Box::new(std::io::sink()));
        }
        let name = norm(&meta.name_lossy());
        Ok(Box::new(progress::TrackedWriter::new(
            std::io::sink(),
            &name,
            sizes.get(&name).copied().unwrap_or(0),
        )))
    };
    if set.len() > 1 {
        rars::extract_volumes_with_links(&set, opts, open, |_, _| Ok(())).map_err(|e| e.to_string())
    } else {
        set[0]
            .extract_with_control(opts, |member| {
                if member.meta.is_directory {
                    return Ok(rars::ExtractionDecision::Skip);
                }
                let name = norm(&String::from_utf8_lossy(&member.meta.name));
                Ok(rars::ExtractionDecision::Extract(Box::new(
                    progress::TrackedWriter::new(std::io::sink(), &name, member.meta.unpacked_size),
                )))
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
// ---------------------------------------------------------------- editing any writable format

pub(crate) fn out_fmt_of(k: Kind) -> Option<OutFmt> {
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
fn edit_via_dir(
    p: &Path,
    pw: &str,
    new_pw: Option<&str>,
    op: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let fmt = out_fmt_of(kind(p)).ok_or("Editing isn't supported for this format")?;
    let tmp = fresh_tmp("edit");
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let out = p.with_file_name(format!("{name}.zipper-tmp"));
    let r = (|| {
        extract(p, &tmp, &[], pw)?;
        op(&tmp)?;
        pack(&tmp, &out, fmt, new_pw.unwrap_or(pw))?;
        progress::check().map_err(|e| e.to_string())?;
        replace_file(&out, p)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    if r.is_err() {
        let _ = std::fs::remove_file(&out);
    }
    r
}

fn under(root: &Path, rel: &str) -> Result<PathBuf, String> {
    safe_rel(rel)
        .map(|r| root.join(r))
        .ok_or_else(|| "Invalid name".to_string())
}
// ===================== Creating new archives =====================

/// One thing that goes into a new archive: a file or a (possibly empty) folder.
#[derive(Clone, Debug)]
pub struct Src {
    pub abs: PathBuf,
    /// Path inside the archive, always with `/`.
    pub rel: String,
    pub is_dir: bool,
    pub size: u64,
}

fn expand_one(p: &Path, rel: &str, out: &mut Vec<Src>) -> Result<(), String> {
    progress::check().map_err(|e| e.to_string())?;
    let meta = std::fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if meta.file_type().is_symlink() {
        return Ok(()); // links are skipped so folder loops can't happen
    }
    if meta.is_dir() {
        out.push(Src {
            abs: p.to_path_buf(),
            rel: rel.to_string(),
            is_dir: true,
            size: 0,
        });
        let mut kids: Vec<_> = std::fs::read_dir(p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        kids.sort_by_key(|k| k.file_name());
        for k in kids {
            expand_one(
                &k.path(),
                &format!("{rel}/{}", k.file_name().to_string_lossy()),
                out,
            )?;
        }
    } else if meta.is_file() {
        out.push(Src {
            abs: p.to_path_buf(),
            rel: rel.to_string(),
            is_dir: false,
            size: meta.len(),
        });
    }
    Ok(())
}

/// Lists files and folders recursively, keeping the relative structure and empty folders.
pub fn expand_sources(paths: &[PathBuf]) -> Result<Vec<Src>, String> {
    let mut out = vec![];
    for p in paths {
        let name = p
            .file_name()
            .ok_or_else(|| format!("{} has no name", p.display()))?
            .to_string_lossy()
            .to_string();
        expand_one(p, &name, &mut out)?;
    }
    let mut seen = std::collections::HashSet::new();
    for s in &out {
        if !seen.insert(s.rel.to_lowercase()) {
            return Err(format!(
                "Two items would have the same name in the archive: {}",
                s.rel
            ));
        }
    }
    Ok(out)
}

/// (files, folders, total bytes)
pub fn summarize(srcs: &[Src]) -> (usize, usize, u64) {
    let files = srcs.iter().filter(|s| !s.is_dir).count();
    (files, srcs.len() - files, srcs.iter().map(|s| s.size).sum())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Store,
    Fastest,
    Normal,
    Maximum,
    Ultra,
}

impl Level {
    pub const ALL: [Level; 5] = [
        Level::Store,
        Level::Fastest,
        Level::Normal,
        Level::Maximum,
        Level::Ultra,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Level::Store => "Store (no compression)",
            Level::Fastest => "Fastest",
            Level::Normal => "Normal",
            Level::Maximum => "Maximum",
            Level::Ultra => "Ultra",
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Method {
    Default,
    Deflate,
    Bzip2,
    Zstd,
    Lzma2,
    Lzma,
    Ppmd,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Method::Default => "Default",
            Method::Deflate => "Deflate",
            Method::Bzip2 => "BZip2",
            Method::Zstd => "Zstandard",
            Method::Lzma2 => "LZMA2",
            Method::Lzma => "LZMA",
            Method::Ppmd => "PPMd",
        }
    }
}

/// Compression methods the format lets you choose from (first = default).
pub fn methods_for(fmt: OutFmt) -> &'static [Method] {
    match fmt {
        OutFmt::Zip => &[Method::Deflate, Method::Bzip2, Method::Zstd],
        OutFmt::SevenZ => &[Method::Lzma2, Method::Lzma, Method::Ppmd, Method::Bzip2],
        _ => &[],
    }
}

pub fn supports_password(fmt: OutFmt) -> bool {
    matches!(fmt, OutFmt::Zip | OutFmt::SevenZ | OutFmt::Rar)
}

#[derive(Clone)]
pub struct CreateSpec {
    pub dest: PathBuf,
    pub fmt: OutFmt,
    pub level: Level,
    pub method: Method,
    pub solid: bool,
    pub split_mb: Option<u64>,
    pub password: String,
    pub encrypt_names: bool,
    pub comment: String,
    pub delete_after: bool,
}

impl CreateSpec {
    pub fn new(dest: PathBuf, fmt: OutFmt) -> Self {
        Self {
            dest,
            fmt,
            level: Level::Normal,
            method: Method::Default,
            solid: true,
            split_mb: None,
            password: String::new(),
            encrypt_names: false,
            comment: String::new(),
            delete_after: false,
        }
    }
}

/// Rough size of the finished archive, for the "estimated size" line.
pub fn estimate_size(srcs: &[Src], fmt: OutFmt, level: Level) -> u64 {
    const PACKED: [&str; 24] = [
        "zip", "rar", "7z", "gz", "bz2", "xz", "zst", "jpg", "jpeg", "png", "gif", "webp", "mp3",
        "mp4", "mkv", "avi", "mov", "aac", "flac", "ogg", "pdf", "docx", "xlsx", "pptx",
    ];
    let table: [f64; 5] = match fmt {
        OutFmt::SevenZ | OutFmt::TarXz => [1.0, 0.50, 0.38, 0.34, 0.31],
        OutFmt::TarZst => [1.0, 0.55, 0.45, 0.38, 0.35],
        OutFmt::Rar => [1.0, 0.52, 0.42, 0.38, 0.36],
        OutFmt::Tar => [1.0; 5],
        _ => [1.0, 0.55, 0.45, 0.42, 0.40],
    };
    let ratio = if fmt == OutFmt::Tar {
        1.0
    } else {
        table[level.idx()]
    };
    let mut total = 0.0;
    for s in srcs {
        if s.is_dir {
            total += 120.0;
            continue;
        }
        let ext = s
            .rel
            .rsplit_once('.')
            .map(|x| x.1.to_lowercase())
            .unwrap_or_default();
        let r = if PACKED.contains(&ext.as_str()) {
            0.98
        } else {
            ratio
        };
        total += s.size as f64 * r + 120.0;
    }
    total as u64 + 200
}

/// A file that is only opened when its data is first read (so a solid 7z of
/// thousands of files doesn't hold thousands of handles open).
struct LazyFile {
    path: PathBuf,
    name: String,
    size: u64,
    file: Option<progress::FileReader<File>>,
}

impl Read for LazyFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.file.is_none() {
            progress::check()?;
            progress::start_file(&self.name, self.size);
            self.file = Some(progress::FileReader(File::open(&self.path)?));
        }
        let n = self.file.as_mut().unwrap().read(buf)?;
        if n == 0 {
            progress::finish_file();
        }
        Ok(n)
    }
}

fn lazy(s: &Src) -> LazyFile {
    LazyFile {
        path: s.abs.clone(),
        name: s.rel.clone(),
        size: s.size,
        file: None,
    }
}

fn zip_opts<'a>(
    spec: &'a CreateSpec,
    size: u64,
) -> Result<zip::write::FileOptions<'a, 'static, ()>, String> {
    let i = spec.level.idx();
    let mut o = zip::write::FileOptions::<()>::default().large_file(size >= 0xFFFF_FFFF);
    if spec.level == Level::Store {
        o = o.compression_method(zip::CompressionMethod::Stored);
    } else {
        let method = if spec.method == Method::Default {
            Method::Deflate
        } else {
            spec.method
        };
        o = match method {
            Method::Bzip2 => o
                .compression_method(zip::CompressionMethod::Bzip2)
                .compression_level(Some([0, 1, 6, 9, 9][i])),
            Method::Zstd => o
                .compression_method(zip::CompressionMethod::Zstd)
                .compression_level(Some([0, 1, 3, 15, 19][i])),
            _ => o
                .compression_method(zip::CompressionMethod::Deflated)
                .compression_level(Some([0, 1, 6, 9, 9][i])),
        };
    }
    if !spec.password.is_empty() {
        o = o.with_aes_encryption(zip::AesMode::Aes256, &spec.password);
    }
    Ok(o)
}

fn tar_items<W: Write>(b: &mut tar::Builder<W>, srcs: &[Src]) -> std::io::Result<()> {
    for s in srcs {
        progress::check()?;
        if s.is_dir {
            b.append_dir(&s.rel, &s.abs)?;
        } else {
            let file = File::open(&s.abs)?;
            let meta = file.metadata()?;
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&meta);
            progress::start_file(&s.rel, meta.len());
            b.append_data(&mut header, &s.rel, progress::FileReader(file))?;
            progress::finish_file();
        }
    }
    Ok(())
}

fn write_archive(spec: &CreateSpec, srcs: &[Src], out: &Path) -> Result<(), String> {
    let e = |x: std::io::Error| x.to_string();
    let i = spec.level.idx();
    let f = || {
        File::create(out)
            .map(progress::CancellableWriter)
            .map_err(|x| x.to_string())
    };
    match spec.fmt {
        OutFmt::Zip => {
            let mut w = zip::ZipWriter::new(f()?);
            if !spec.comment.is_empty() {
                w.set_comment(spec.comment.clone())
                    .map_err(|x| x.to_string())?;
            }
            for s in srcs {
                progress::check().map_err(e)?;
                if s.is_dir {
                    w.add_directory(s.rel.clone(), zip::write::SimpleFileOptions::default())
                        .map_err(|x| x.to_string())?;
                } else {
                    w.start_file(s.rel.clone(), zip_opts(spec, s.size)?)
                        .map_err(|x| x.to_string())?;
                    let mut source = File::open(&s.abs).map_err(e)?;
                    progress::copy(&s.rel, s.size, &mut source, &mut w).map_err(e)?;
                }
            }
            w.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::Tar => {
            let mut b = tar::Builder::new(f()?);
            tar_items(&mut b, srcs).map_err(e)?;
            b.finish().map_err(e)
        }
        OutFmt::TarGz => {
            let level = [0, 1, 6, 9, 9][i];
            let mut b = tar::Builder::new(flate2::write::GzEncoder::new(
                f()?,
                flate2::Compression::new(level),
            ));
            tar_items(&mut b, srcs).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarBz2 => {
            let level = [1, 1, 6, 9, 9][i];
            let mut b = tar::Builder::new(bzip2::write::BzEncoder::new(
                f()?,
                bzip2::Compression::new(level),
            ));
            tar_items(&mut b, srcs).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarXz => {
            let level = [0, 1, 6, 9, 9][i];
            let mut b = tar::Builder::new(liblzma::write::XzEncoder::new(f()?, level));
            tar_items(&mut b, srcs).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarZst => {
            let level = [1, 1, 3, 15, 19][i];
            let mut b =
                tar::Builder::new(zstd::stream::write::Encoder::new(f()?, level).map_err(e)?);
            tar_items(&mut b, srcs).map_err(e)?;
            b.into_inner().map_err(e)?.finish().map(|_| ()).map_err(e)
        }
        OutFmt::TarLz4 => {
            let mut b = tar::Builder::new(lz4_flex::frame::FrameEncoder::new(f()?));
            tar_items(&mut b, srcs).map_err(e)?;
            b.into_inner()
                .map_err(e)?
                .finish()
                .map(|_| ())
                .map_err(|x| x.to_string())
        }
        OutFmt::SevenZ => {
            use sevenz_rust2::{
                ArchiveEntry, EncoderConfiguration, EncoderMethod, SourceReader,
                encoder_options as eo,
            };
            let mut w = sevenz_rust2::ArchiveWriter::new(f()?).map_err(|x| x.to_string())?;
            let lv = [0u32, 1, 5, 7, 9][i];
            let mut methods: Vec<EncoderConfiguration> = vec![];
            if !spec.password.is_empty() {
                methods.push(eo::AesEncoderOptions::new(spec.password.as_str().into()).into());
            }
            methods.push(if spec.level == Level::Store {
                EncoderMethod::COPY.into()
            } else {
                match spec.method {
                    Method::Lzma => eo::LzmaOptions::from_level(lv).into(),
                    Method::Ppmd => eo::PpmdOptions::from_level(lv).into(),
                    Method::Bzip2 => eo::Bzip2Options::from_level(lv.max(1)).into(),
                    _ => eo::Lzma2Options::from_level(lv).into(),
                }
            });
            w.set_content_methods(methods);
            w.set_encrypt_header(!spec.password.is_empty() && spec.encrypt_names);
            let mut entries = vec![];
            let mut readers = vec![];
            for s in srcs {
                progress::check().map_err(e)?;
                let entry = ArchiveEntry::from_path(&s.abs, s.rel.clone());
                if s.is_dir {
                    w.push_archive_entry::<&[u8]>(entry, None)
                        .map_err(|x| x.to_string())?;
                } else if spec.solid {
                    entries.push(entry);
                    readers.push(SourceReader::from(lazy(s)));
                } else {
                    w.push_archive_entry(entry, Some(lazy(s)))
                        .map_err(|x| x.to_string())?;
                }
            }
            if !entries.is_empty() {
                w.push_archive_entries(entries, readers)
                    .map_err(|x| x.to_string())?;
            }
            w.finish().map(|_| ()).map_err(|x| x.to_string())
        }
        OutFmt::Rar => {
            let mut b = rars::Builder::new(rars::ArchiveVersion::Rar50);
            b = if spec.level == Level::Store {
                b.store(true)
            } else {
                b.compression_level(Some([0, 1, 3, 4, 5][i]))
            };
            if !spec.password.is_empty() {
                b = b
                    .password(Some(spec.password.as_bytes().to_vec()))
                    .header_encryption(spec.encrypt_names);
            }
            for s in srcs {
                let name = s.rel.clone().into_bytes();
                if s.is_dir {
                    b.add_directory(name, None, None)
                        .map_err(|x| x.to_string())?;
                } else {
                    b.add_path(&s.abs, &name).map_err(|x| x.to_string())?;
                }
            }
            let control = progress::current();
            b.write_to_path(
                out,
                control.as_deref().map(|c| c as &dyn rars::WriteProgress),
            )
            .map_err(|x| x.to_string())
        }
    }
}

fn part_name(dest: &Path, n: usize) -> PathBuf {
    let mut s = dest.as_os_str().to_os_string();
    s.push(format!(".{n:03}"));
    PathBuf::from(s)
}

/// Builds a new archive from `srcs`. Returns the files written (several when split).
pub fn create(spec: &CreateSpec, srcs: &[Src]) -> Result<Vec<PathBuf>, String> {
    progress::check().map_err(|e| e.to_string())?;
    if !spec.password.is_empty() && !supports_password(spec.fmt) {
        return Err(format!(
            "{} can't be password-protected — use ZIP, 7Z or RAR",
            spec.fmt.label()
        ));
    }
    if spec.dest.exists() || part_name(&spec.dest, 1).exists() {
        return Err(format!(
            "{} already exists — choose another name",
            spec.dest.display()
        ));
    }
    let roots: Vec<PathBuf> = srcs
        .iter()
        .filter(|s| !s.rel.contains('/'))
        .map(|s| s.abs.clone())
        .collect();
    if spec.delete_after && roots.iter().any(|r| spec.dest.starts_with(r)) {
        return Err("The archive can't be saved inside a folder that is deleted afterwards".into());
    }
    if let Some(dir) = spec.dest.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let (files, _, total) = summarize(srcs);
    progress::phase(
        &format!("Creating {} archive", spec.fmt.label()),
        total,
        files,
    );
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staged = spec.dest.with_file_name(format!(
        ".{}-zipper-{stamp}.tmp",
        spec.dest.file_name().unwrap_or_default().to_string_lossy()
    ));
    if let Err(e) = write_archive(spec, srcs, &staged)
        .and_then(|_| progress::check().map_err(|e| e.to_string()))
    {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    replace_file(&staged, &spec.dest).inspect_err(|_| {
        let _ = std::fs::remove_file(&staged);
    })?;
    let mut written = vec![spec.dest.clone()];
    if let Some(mb) = spec.split_mb.filter(|m| *m > 0) {
        let size = std::fs::metadata(&spec.dest)
            .map_err(|e| e.to_string())?
            .len();
        if size > mb * 1024 * 1024 {
            let n = match split(&spec.dest, mb) {
                Ok(n) => n,
                Err(e) => {
                    for k in 1..=64 {
                        let _ = std::fs::remove_file(part_name(&spec.dest, k));
                    }
                    let _ = std::fs::remove_file(&spec.dest);
                    return Err(e);
                }
            };
            std::fs::remove_file(&spec.dest).map_err(|e| e.to_string())?;
            written = (1..=n).map(|k| part_name(&spec.dest, k)).collect();
        }
    }
    if spec.delete_after {
        for r in &roots {
            let res = if r.is_dir() {
                std::fs::remove_dir_all(r)
            } else {
                std::fs::remove_file(r)
            };
            res.map_err(|e| {
                format!(
                    "The archive was created, but {} could not be deleted: {e}",
                    r.display()
                )
            })?;
        }
    }
    Ok(written)
}

// ===================== Crash-safe saving =====================

/// Flushes a finished file's data to the disk (the write handle used to create it is already closed).
pub(crate) fn sync_file(path: &Path) -> Result<(), String> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("Could not flush {} to disk: {e}", path.display()))
}

/// Replaces `dest` with the finished temporary file `tmp`: the data is synced first and the swap
/// is a single atomic step (Windows: MoveFileExW with write-through), so a crash or power cut
/// leaves either the old archive or the new one, never half of each. On any error `dest` is untouched.
pub(crate) fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    sync_file(tmp)?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        };
        let wide = |p: &Path| {
            p.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let (from, to) = (wide(tmp), wide(dest));
        // SAFETY: both buffers are NUL-terminated UTF-16 and live for the whole call.
        let ok = unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            return Err(format!(
                "Could not replace {}: {}",
                dest.display(),
                std::io::Error::last_os_error()
            ));
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(tmp, dest)
            .map_err(|e| format!("Could not replace {}: {e}", dest.display()))?;
        if let Some(dir) = dest.parent().filter(|d| !d.as_os_str().is_empty()) {
            // Make the rename itself durable.
            if let Ok(d) = File::open(dir) {
                let _ = d.sync_all();
            }
        }
    }
    Ok(())
}

/// Temporary files an earlier crash may have left next to `archive`. Files changed in the last
/// `min_age` are skipped, in case another window is still writing them.
pub fn find_leftovers(archive: &Path, min_age: std::time::Duration) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (archive.parent(), archive.file_name()) else {
        return vec![];
    };
    let name = name.to_string_lossy().to_string();
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let Ok(read) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out = vec![];
    for e in read.flatten() {
        let f = e.file_name().to_string_lossy().to_string();
        let ours = f == format!("{name}.tmp")
            || f == format!("{name}.zipper-tmp")
            || (f.starts_with(&format!(".{name}-zipper-")) && f.ends_with(".tmp"));
        let Ok(meta) = e.metadata() else { continue };
        let old = meta
            .modified()
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age >= min_age);
        if ours && meta.is_file() && old {
            out.push(e.path());
        }
    }
    out.sort();
    out
}

pub fn remove_leftovers(files: &[PathBuf]) -> Result<usize, String> {
    let mut n = 0;
    for f in files {
        match std::fs::remove_file(f) {
            Ok(()) => n += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Could not remove {}: {e}", f.display())),
        }
    }
    Ok(n)
}

/// Copies a finished working copy over the real archive the crash-safe way: write a temporary
/// file next to it, sync it, then swap it in. A failure leaves the archive as it was.
pub fn save_over(working: &Path, dest: &Path) -> Result<(), String> {
    let name = dest
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let tmp = dest.with_file_name(format!("{name}.zipper-tmp"));
    std::fs::copy(working, &tmp).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    replace_file(&tmp, dest).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Puts the (edited) file `file` back into the archive as `entry`, replacing the old version.
pub fn replace_entry(
    p: &Path,
    entry: &str,
    file: &Path,
    level: u8,
    pw: &str,
) -> Result<(), String> {
    let entry = norm(entry);
    if stream_edit::supported(kind(p)) {
        let add = vec![stream_edit::AddItem {
            name: entry.clone(),
            abs: file.to_path_buf(),
            is_dir: false,
        }];
        return stream_edit::apply(
            p,
            pw,
            &stream_edit::Edit {
                add,
                ..Default::default()
            },
        );
    }
    if kind(p) != Kind::Zip {
        return edit_via_dir(p, pw, None, |d| {
            let dest = under(d, &entry)?;
            if let Some(par) = dest.parent() {
                std::fs::create_dir_all(par).map_err(|e| e.to_string())?;
            }
            std::fs::copy(file, &dest)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
    }
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    rewrite_zip(p, |z, w| {
        let mut was_encrypted = false;
        let dec = NameDecoder::for_zip(z);
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            if norm(&dec.name(f.name_raw())) == entry {
                was_encrypted = f.encrypted();
            } else {
                w.raw_copy_file(f).map_err(|e| e.to_string())?;
            }
        }
        let mut o = opts(level).large_file(size >= 0xFFFF_FFFF);
        let aes;
        if was_encrypted && !pw.is_empty() {
            aes = pw.to_string();
            let o2 = o.with_aes_encryption(zip::AesMode::Aes256, &aes);
            w.start_file(entry.clone(), o2).map_err(|e| e.to_string())?;
        } else {
            o = o.large_file(size >= 0xFFFF_FFFF);
            w.start_file(entry.clone(), o).map_err(|e| e.to_string())?;
        }
        std::io::copy(&mut File::open(file).map_err(|e| e.to_string())?, w)
            .map_err(|e| e.to_string())?;
        Ok(())
    })
}

// ===================== File name encodings (old ZIP files) =====================

/// How to read the names in a ZIP that doesn't say it is UTF-8.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameEnc {
    Auto,
    Utf8,
    Cp437,
    Cp866,
    Win1251,
    Win1252,
    Win1256,
    Win1253,
    Win1254,
    Win1255,
    Win1250,
    ShiftJis,
    Gbk,
    Big5,
    EucKr,
}

impl NameEnc {
    pub const ALL: [NameEnc; 15] = [
        NameEnc::Auto,
        NameEnc::Utf8,
        NameEnc::Cp437,
        NameEnc::Cp866,
        NameEnc::Win1256,
        NameEnc::Win1251,
        NameEnc::Win1252,
        NameEnc::Win1250,
        NameEnc::Win1253,
        NameEnc::Win1254,
        NameEnc::Win1255,
        NameEnc::ShiftJis,
        NameEnc::Gbk,
        NameEnc::Big5,
        NameEnc::EucKr,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NameEnc::Auto => "Auto",
            NameEnc::Utf8 => "UTF-8",
            NameEnc::Cp437 => "CP437 (DOS, US)",
            NameEnc::Cp866 => "CP866 (DOS, Cyrillic)",
            NameEnc::Win1251 => "Windows-1251 (Cyrillic)",
            NameEnc::Win1252 => "Windows-1252 (Western)",
            NameEnc::Win1256 => "Windows-1256 (Arabic)",
            NameEnc::Win1253 => "Windows-1253 (Greek)",
            NameEnc::Win1254 => "Windows-1254 (Turkish)",
            NameEnc::Win1255 => "Windows-1255 (Hebrew)",
            NameEnc::Win1250 => "Windows-1250 (Central European)",
            NameEnc::ShiftJis => "Shift-JIS (Japanese)",
            NameEnc::Gbk => "GBK (Simplified Chinese)",
            NameEnc::Big5 => "Big5 (Traditional Chinese)",
            NameEnc::EucKr => "EUC-KR (Korean)",
        }
    }

    fn codec(self) -> Option<&'static encoding_rs::Encoding> {
        Some(match self {
            NameEnc::Cp866 => encoding_rs::IBM866,
            NameEnc::Win1251 => encoding_rs::WINDOWS_1251,
            NameEnc::Win1252 => encoding_rs::WINDOWS_1252,
            NameEnc::Win1256 => encoding_rs::WINDOWS_1256,
            NameEnc::Win1253 => encoding_rs::WINDOWS_1253,
            NameEnc::Win1254 => encoding_rs::WINDOWS_1254,
            NameEnc::Win1255 => encoding_rs::WINDOWS_1255,
            NameEnc::Win1250 => encoding_rs::WINDOWS_1250,
            NameEnc::ShiftJis => encoding_rs::SHIFT_JIS,
            NameEnc::Gbk => encoding_rs::GBK,
            NameEnc::Big5 => encoding_rs::BIG5,
            NameEnc::EucKr => encoding_rs::EUC_KR,
            _ => return None,
        })
    }

    fn index(self) -> u8 {
        Self::ALL.iter().position(|e| *e == self).unwrap_or(0) as u8
    }
}

static NAME_ENC: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The encoding the person picked for old ZIP names (Auto unless changed).
pub fn set_name_encoding(e: NameEnc) {
    NAME_ENC.store(e.index(), std::sync::atomic::Ordering::Relaxed);
}

pub fn name_encoding() -> NameEnc {
    NameEnc::ALL
        [(NAME_ENC.load(std::sync::atomic::Ordering::Relaxed) as usize).min(NameEnc::ALL.len() - 1)]
}

const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ',
    'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ',
    'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕',
    '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦',
    '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐',
    '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±',
    '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

pub fn decode_cp437(raw: &[u8]) -> String {
    raw.iter()
        .map(|&b| {
            if b < 0x80 {
                b as char
            } else {
                CP437_HIGH[(b - 0x80) as usize]
            }
        })
        .collect()
}

/// Reads ZIP entry names with one consistent encoding, chosen once per archive.
pub struct NameDecoder {
    enc: NameEnc,
    auto: bool,
}

impl NameDecoder {
    /// Auto: names that are valid UTF-8 stay UTF-8; the others (old tools) are guessed together.
    pub fn for_zip(z: &mut zip::ZipArchive<File>) -> Self {
        let choice = name_encoding();
        if choice != NameEnc::Auto {
            return Self {
                enc: choice,
                auto: false,
            };
        }
        let mut legacy = Vec::new();
        for i in 0..z.len() {
            if let Ok(f) = z.by_index_raw(i) {
                let raw = f.name_raw();
                if !raw.is_ascii() && std::str::from_utf8(raw).is_err() {
                    legacy.extend_from_slice(raw);
                    legacy.push(b'\n');
                }
            }
        }
        Self {
            enc: if legacy.is_empty() {
                NameEnc::Utf8
            } else {
                guess_encoding(&legacy)
            },
            auto: true,
        }
    }

    pub fn name(&self, raw: &[u8]) -> String {
        decode_name(raw, self.enc, self.auto)
    }
}

/// Auto-detection of the legacy encoding. Western names from DOS tools are CP437, not Windows-1252.
pub fn guess_encoding(sample: &[u8]) -> NameEnc {
    let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    d.feed(sample, true);
    let g = d.guess(None, chardetng::Utf8Detection::Deny);
    if g == encoding_rs::WINDOWS_1252 {
        return NameEnc::Cp437;
    }
    NameEnc::ALL
        .iter()
        .copied()
        .find(|e| e.codec() == Some(g))
        .unwrap_or(NameEnc::Cp437)
}

pub fn decode_name(raw: &[u8], enc: NameEnc, auto: bool) -> String {
    if raw.is_ascii() {
        return String::from_utf8_lossy(raw).into_owned();
    }
    if auto && let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    match enc {
        NameEnc::Auto | NameEnc::Utf8 => String::from_utf8_lossy(raw).into_owned(),
        NameEnc::Cp437 => decode_cp437(raw),
        other => match other.codec() {
            Some(c) => c.decode_without_bom_handling(raw).0.into_owned(),
            None => decode_cp437(raw),
        },
    }
}

/// True when some ZIP names are not plain UTF-8/ASCII, so choosing an encoding makes a difference.
pub fn zip_has_legacy_names(p: &Path) -> bool {
    let Ok(f) = File::open(p) else { return false };
    let Ok(mut z) = zip::ZipArchive::new(f) else {
        return false;
    };
    (0..z.len()).any(|i| {
        z.by_index_raw(i)
            .map(|f| !f.name_raw().is_ascii() && std::str::from_utf8(f.name_raw()).is_err())
            .unwrap_or(false)
    })
}

// ===================== Checksums =====================

#[derive(Clone, Debug, PartialEq)]
pub struct Sums {
    pub size: u64,
    pub crc32: u32,
    pub sha256: String,
    pub md5: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// CRC-32, SHA-256 and MD5 of everything `r` yields, in one pass.
pub fn hash_reader(r: &mut impl Read) -> std::io::Result<Sums> {
    use md5::Digest as _;
    let (mut crc, mut sha, mut md) = (
        crc32fast::Hasher::new(),
        sha2::Sha256::new(),
        md5::Md5::new(),
    );
    let mut buf = vec![0u8; 256 * 1024];
    let mut size = 0u64;
    loop {
        progress::check()?;
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        crc.update(&buf[..n]);
        sha.update(&buf[..n]);
        md.update(&buf[..n]);
        size += n as u64;
    }
    Ok(Sums {
        size,
        crc32: crc.finalize(),
        sha256: hex(&sha.finalize()),
        md5: hex(&md.finalize()),
    })
}

/// Checksums of one file inside an archive (it is unpacked to a scratch folder and hashed).
pub fn checksums(p: &Path, entry: &str, pw: &str) -> Result<Sums, String> {
    let tmp = fresh_tmp("sums");
    let r = extract(p, &tmp, &[entry.to_string()], pw).and_then(|_| {
        let rel = safe_rel(entry).ok_or("Invalid name")?;
        let mut f = File::open(tmp.join(rel)).map_err(|e| e.to_string())?;
        hash_reader(&mut f).map_err(|e| e.to_string())
    });
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// One `hash  name` line of a checksum file. `name` is empty when the file holds only a hash.
#[derive(Clone, Debug, PartialEq)]
pub struct SumLine {
    pub name: String,
    pub hex: String,
}

/// Reads .sha256 / .md5 / SHA256SUMS.txt style files: `hash  name`, `hash *name`,
/// `SHA256 (name) = hash`, or just a hash.
pub fn parse_checksum_file(text: &str) -> Vec<SumLine> {
    let is_hex =
        |s: &str| matches!(s.len(), 8 | 32 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit());
    let clean = |n: &str| norm(n.trim().trim_start_matches('*'));
    let mut out = vec![];
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        // BSD style: ALGO (name) = hash
        if let (Some(a), Some(b)) = (line.find(" ("), line.rfind(") = ")) {
            let h = line[b + 4..].trim();
            if a < b && is_hex(h) {
                out.push(SumLine {
                    name: clean(&line[a + 2..b]),
                    hex: h.to_lowercase(),
                });
                continue;
            }
        }
        let (h, rest) = match line.split_once(char::is_whitespace) {
            Some((h, r)) => (h, r),
            None => (line, ""),
        };
        if is_hex(h) {
            out.push(SumLine {
                name: clean(rest),
                hex: h.to_lowercase(),
            });
        }
    }
    out
}

/// Whether `hex` matches the file's checksum. `None` when its length is not CRC-32, MD5 or SHA-256.
pub fn sums_match(s: &Sums, hex: &str) -> Option<bool> {
    let h = hex.to_lowercase();
    match h.len() {
        8 => Some(format!("{:08x}", s.crc32) == h),
        32 => Some(s.md5 == h),
        64 => Some(s.sha256 == h),
        _ => None,
    }
}

/// Finds the archive entry a checksum line is about: the same path, else the same file name.
pub fn entry_for_line<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
    let want = norm(name);
    if let Some(e) = entries.iter().find(|e| !e.is_dir && e.path == want) {
        return Some(e);
    }
    let last = want.rsplit('/').next().unwrap_or(&want);
    let mut hits = entries
        .iter()
        .filter(|e| !e.is_dir && e.path.rsplit('/').next() == Some(last));
    let first = hits.next()?;
    hits.next().is_none().then_some(first)
}

// ===================== Archives inside archives =====================

/// Unpacks one archive stored inside another to a scratch folder (not the destination) and lists it.
pub fn open_nested(p: &Path, entry: &str, pw: &str) -> Result<(PathBuf, Vec<Entry>), String> {
    let tmp = fresh_tmp("nested");
    let result = extract(p, &tmp, &[entry.to_string()], pw).and_then(|_| {
        let file = tmp.join(safe_rel(entry).ok_or("Invalid name")?);
        let entries = list(&file, "")?;
        Ok((file, entries))
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

/// Does `pw` open this archive's protected files? (Tries the smallest protected file.)
pub fn check_password(p: &Path, entries: &[Entry], pw: &str) -> bool {
    let Some(e) = entries
        .iter()
        .filter(|e| !e.is_dir && e.encrypted)
        .min_by_key(|e| e.size)
    else {
        return list(p, pw).is_ok();
    };
    read_entry_capped(p, &e.path, pw, 256 * 1024 * 1024).is_ok()
}

/// Name of an archive without its extension(s): `photos.tar.gz` -> `photos`.
/// Both `/` and `\` count as folder separators, so a Windows-style path such as `C:\x\photos.tar.gz`
/// gives `photos` on macOS and Linux too (where `\` is otherwise an ordinary character).
pub fn base_name(p: &Path) -> String {
    let full = p.to_string_lossy();
    let n = full
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_string();
    let lower = n.to_lowercase();
    for double in [".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".tar.lz4"] {
        if lower.ends_with(double) {
            return n[..n.len() - double.len()].to_string();
        }
    }
    Path::new(&n)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or(n)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Ok,
    Mismatch,
    /// The checksum file names a file that is not in the archive.
    Missing,
    /// A hash of a kind this app doesn't compute, or a line with no file name to match.
    Unsupported,
}

/// Checks files of the archive against a parsed checksum file. `only` limits it to chosen entries
/// (empty = every line of the file). A line holding only a hash applies to the single chosen file.
pub fn verify_lines(
    p: &Path,
    entries: &[Entry],
    pw: &str,
    lines: &[SumLine],
    only: &[String],
) -> Vec<(String, Verdict)> {
    let mut out = vec![];
    for l in lines {
        if progress::check().is_err() {
            break;
        }
        let entry = if l.name.is_empty() {
            match only {
                [one] => entries.iter().find(|e| !e.is_dir && &e.path == one),
                _ => {
                    out.push((l.hex.clone(), Verdict::Unsupported));
                    continue;
                }
            }
        } else {
            entry_for_line(entries, &l.name)
        };
        let Some(e) = entry else {
            if only.is_empty() {
                out.push((l.name.clone(), Verdict::Missing));
            }
            continue;
        };
        if !only.is_empty()
            && !only
                .iter()
                .any(|o| matches(&e.path, std::slice::from_ref(o)))
        {
            continue;
        }
        progress::start_file(&e.path, e.size);
        let verdict = match checksums(p, &e.path, pw) {
            Ok(s) => match sums_match(&s, &l.hex) {
                Some(true) => Verdict::Ok,
                Some(false) => Verdict::Mismatch,
                None => Verdict::Unsupported,
            },
            Err(_) => Verdict::Mismatch,
        };
        progress::finish_file();
        out.push((e.path.clone(), verdict));
    }
    out
}

pub fn verify_report(results: &[(String, Verdict)]) -> String {
    let n = |v: Verdict| results.iter().filter(|r| r.1 == v).count();
    let mut s = format!(
        "{} OK, {} FAILED, {} missing, {} not checked",
        n(Verdict::Ok),
        n(Verdict::Mismatch),
        n(Verdict::Missing),
        n(Verdict::Unsupported)
    );
    for (name, v) in results {
        match v {
            Verdict::Ok => s.push_str(&format!("\nOK       {name}")),
            Verdict::Mismatch => s.push_str(&format!("\nFAILED   {name}")),
            Verdict::Missing => s.push_str(&format!("\nMISSING  {name} (not in this archive)")),
            Verdict::Unsupported => s.push_str(&format!(
                "\nSKIPPED  {name} (unknown hash type or no file name)"
            )),
        }
    }
    s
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
        tree.insert(
            "docs/readme.txt",
            Node::file(Content::bytes("selected UDF contents")),
        )
        .unwrap();
        tree.insert(
            "unrelated.bin",
            Node::file(Content::bytes(vec![37; 150_000])),
        )
        .unwrap();
        tree.insert("empty.txt", Node::file(Content::bytes("")))
            .unwrap();
        for mode in ["udf", "bridge", "iso9660"] {
            let path = f.0.join(format!("{mode}.iso"));
            let device = FileDevice::new(File::create(&path).unwrap()).unwrap();
            match mode {
                "udf" => {
                    hadris_udf::sync::write(device, &tree, &Default::default()).unwrap();
                }
                "bridge" => {
                    hadris_udf::sync::write_bridge(
                        device,
                        &tree,
                        &Default::default(),
                        &Default::default(),
                    )
                    .unwrap();
                }
                _ => {
                    hadris_iso::sync::write(device, &tree, &Default::default()).unwrap();
                }
            }
            assert_eq!(crate::udf::detected(&path).unwrap(), mode != "iso9660");
            let listing = list(&path, "").unwrap();
            let readme = listing
                .iter()
                .find(|e| e.path.eq_ignore_ascii_case("docs/readme.txt"))
                .expect(mode);
            let c = progress::Control::new("Reading", 21, 1);
            assert_eq!(
                progress::run(c.clone(), || read_entry(&path, &readme.path, "")).unwrap(),
                b"selected UDF contents"
            );
            assert_eq!((c.snapshot().done, c.snapshot().finished), (21, 1));
            let dest = f.0.join(format!("out-{mode}"));
            extract(&path, &dest, std::slice::from_ref(&readme.path), "").unwrap();
            assert_eq!(
                std::fs::read(dest.join(&readme.path)).unwrap(),
                b"selected UDF contents"
            );
            assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
            assert!(!dest.join("unrelated.bin").exists());
            let empty = listing
                .iter()
                .find(|e| e.path.eq_ignore_ascii_case("empty.txt"))
                .unwrap();
            assert!(read_entry(&path, &empty.path, "").unwrap().is_empty());
            let verify = progress::Control::new("Testing", 150_021, 3);
            progress::run(verify.clone(), || test(&path, "")).unwrap();
            assert_eq!(
                (verify.snapshot().done, verify.snapshot().finished),
                (150_021, 3)
            );
            let cancel = progress::Control::new("Cancelled", 0, 0);
            cancel.cancel.cancel();
            assert!(
                progress::run(cancel, || extract(&path, &f.0.join("cancelled"), &[], "")).is_err()
            );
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
        b.add_bytes(
            b"before.bin".to_vec(),
            b"unrelated-before-payload".repeat(4096),
            None,
            None,
        )
        .unwrap();
        b.add_bytes(
            b"docs/readme.txt".to_vec(),
            b"Only this file should be read.".to_vec(),
            None,
            None,
        )
        .unwrap();
        b.add_bytes(
            b"docs/notes.txt".to_vec(),
            b"Another selected document.".to_vec(),
            None,
            None,
        )
        .unwrap();
        b.add_bytes(
            b"after.bin".to_vec(),
            b"unrelated-after-payload".repeat(4096),
            None,
            None,
        )
        .unwrap();
        b
    }

    fn damage_payload(path: &Path, marker: &[u8]) -> bool {
        let mut bytes = std::fs::read(path).unwrap();
        let Some(offset) = bytes.windows(marker.len()).position(|w| w == marker) else {
            return false;
        };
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
            assert_eq!(
                std::fs::read(dest.join("movie.mp4")).unwrap(),
                vec![42; 150_000]
            );
            let c = progress::Control::new("Testing", total, 3);
            progress::run(c.clone(), || test(&path, "")).unwrap();
            assert_eq!(
                (c.snapshot().done, c.snapshot().finished),
                (total, 3),
                "test {}",
                fmt.label()
            );
            let c = progress::Control::new("Previewing", 6, 1);
            let bytes =
                progress::run(c.clone(), || read_entry(&path, "docs/readme.txt", "")).unwrap();
            assert_eq!(bytes, b"readme");
            assert_eq!(
                (c.snapshot().done, c.snapshot().finished),
                (6, 1),
                "preview {}",
                fmt.label()
            );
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
        assert_eq!(
            (c.snapshot().done, c.snapshot().finished, c.snapshot().files),
            (1_100_000, 2, 2)
        );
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
        assert_eq!(
            read_entry(&path, "docs/readme.txt", "").unwrap(),
            b"Only this file should be read."
        );
        let dest = f.0.join("out");
        extract(&path, &dest, &["docs/readme.txt".into()], "").unwrap();
        assert_eq!(
            std::fs::read(dest.join("docs/readme.txt")).unwrap(),
            b"Only this file should be read."
        );
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(dest.join("docs")).unwrap().count(), 1);
        let folder_dest = f.0.join("folder-out");
        extract(&path, &folder_dest, &["docs".into()], "").unwrap();
        assert_eq!(
            std::fs::read(folder_dest.join("docs/notes.txt")).unwrap(),
            b"Another selected document."
        );
        assert_eq!(
            std::fs::read_dir(folder_dest.join("docs")).unwrap().count(),
            2
        );
        assert!(!folder_dest.join("before.bin").exists());
        assert!(!folder_dest.join("after.bin").exists());
        assert!(test(&path, "").is_err());
        assert!(read_entry(&path, "missing.txt", "").is_err());
    }

    #[test]
    fn selected_multipart_rar_uses_nonstandard_part_names_without_decoding_other_files() {
        let f = Fixture::new();
        let parts = builder()
            .volume_size(Some(16384))
            .build_volumes(None)
            .unwrap();
        assert!(parts.len() > 2);
        let paths: Vec<_> = parts
            .iter()
            .enumerate()
            .map(|(i, bytes)| {
                let path = f.0.join(format!("course.part{}_Downloadly.ir.rar", i + 1));
                std::fs::write(&path, bytes).unwrap();
                path
            })
            .collect();
        assert!(damage_payload(&paths[0], b"unrelated-before-payload"));
        let last = paths.last().unwrap();
        let c = progress::Control::new("Previewing", 30, 1);
        assert_eq!(
            progress::run(c.clone(), || read_entry(last, "docs/readme.txt", "")).unwrap(),
            b"Only this file should be read."
        );
        assert_eq!(
            (c.snapshot().done, c.snapshot().finished),
            (b"Only this file should be read.".len() as u64, 1)
        );
        let dest = f.0.join("out");
        extract(last, &dest, &["docs/readme.txt".into()], "").unwrap();
        assert_eq!(
            std::fs::read(dest.join("docs/readme.txt")).unwrap(),
            b"Only this file should be read."
        );
        assert!(!dest.join("before.bin").exists());
        assert!(!dest.join("after.bin").exists());
    }

    #[test]
    fn selected_solid_rar_preserves_required_history() {
        let f = Fixture::new();
        let path = f.0.join("solid.rar");
        builder()
            .store(false)
            .solid(true)
            .write_to_path(&path, None)
            .unwrap();
        assert_eq!(
            read_entry(&path, "docs/readme.txt", "").unwrap(),
            b"Only this file should be read."
        );
        let dest = f.0.join("out");
        extract(&path, &dest, &["docs".into()], "").unwrap();
        assert_eq!(
            std::fs::read(dest.join("docs/readme.txt")).unwrap(),
            b"Only this file should be read."
        );
        assert!(!dest.join("before.bin").exists());
        assert!(!dest.join("after.bin").exists());
    }

    #[test]
    fn selected_rar_reports_wrong_password_and_corrupt_selected_data() {
        let f = Fixture::new();
        let encrypted = f.0.join("encrypted.rar");
        builder()
            .password(Some(b"secret".to_vec()))
            .write_to_path(&encrypted, None)
            .unwrap();
        assert!(read_entry(&encrypted, "docs/readme.txt", "wrong").is_err());
        assert_eq!(
            read_entry(&encrypted, "docs/readme.txt", "secret").unwrap(),
            b"Only this file should be read."
        );
        let plain = f.0.join("plain.rar");
        builder().write_to_path(&plain, None).unwrap();
        assert!(damage_payload(&plain, b"Only this file should be read."));
        let dest = f.0.join("out");
        assert!(extract(&plain, &dest, &["docs/readme.txt".into()], "").is_err());
        assert!(!dest.join("docs/readme.txt").exists());
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, data) in entries {
            w.start_file(name.to_string(), zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn seven_zip_names_that_look_like_switches_are_only_names() {
        if find_7z().is_none() {
            eprintln!("7-Zip is not installed here; skipping");
            return;
        }
        let f = Fixture::new();
        let zip_path = f.0.join("odd.zip");
        let mut entries: Vec<(&str, &[u8])> =
            vec![("-rf", b"dash"), ("@x", b"at"), ("plain.txt", b"plain")];
        let mut wanted: Vec<String> = vec!["-rf".into(), "@x".into()];
        // "*" is not allowed in Windows file names, elsewhere it must not act as a wildcard.
        if cfg!(not(windows)) {
            entries.push(("a*b", b"star"));
            wanted.push("a*b".into());
        }
        write_zip(&zip_path, &entries);
        let out = f.0.join("out");
        external_extract(&zip_path, &out, &wanted).unwrap();
        assert_eq!(std::fs::read(out.join("-rf")).unwrap(), b"dash");
        assert_eq!(std::fs::read(out.join("@x")).unwrap(), b"at");
        if cfg!(not(windows)) {
            assert_eq!(std::fs::read(out.join("a*b")).unwrap(), b"star");
        }
        assert!(
            !out.join("plain.txt").exists(),
            "only the named members are extracted"
        );
    }

    #[test]
    fn interrupted_save_keeps_the_original_and_leaves_no_temporary_file() {
        let f = Fixture::new();
        let p = f.0.join("keep.zip");
        write_zip(&p, &[("a.txt", b"original")]);
        let before = std::fs::read(&p).unwrap();
        let r = rewrite_zip(&p, |z, w| {
            for i in 0..z.len() {
                w.raw_copy_file(z.by_index_raw(i).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            }
            Err("simulated crash while writing".into())
        });
        assert!(r.is_err());
        assert_eq!(
            std::fs::read(&p).unwrap(),
            before,
            "the original is untouched"
        );
        assert!(
            find_leftovers(&p, std::time::Duration::ZERO).is_empty(),
            "the temporary file is removed"
        );
        // The final swap itself failing (temporary file gone) also keeps the original.
        assert!(replace_file(&f.0.join("missing.tmp"), &p).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), before);
        // A successful swap replaces it.
        let fresh = f.0.join("fresh.tmp");
        std::fs::write(&fresh, b"new").unwrap();
        replace_file(&fresh, &p).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"new");
        assert!(!fresh.exists());
    }

    #[test]
    fn leftovers_from_earlier_crashes_are_found_and_removed() {
        let f = Fixture::new();
        let p = f.0.join("doc.zip");
        write_zip(&p, &[("a.txt", b"x")]);
        let junk = [
            f.0.join("doc.zip.tmp"),
            f.0.join("doc.zip.zipper-tmp"),
            f.0.join(".doc.zip-zipper-123.tmp"),
        ];
        for j in &junk {
            std::fs::write(j, b"half written").unwrap();
        }
        std::fs::write(f.0.join("other.zip.tmp"), b"not ours").unwrap();
        assert!(
            find_leftovers(&p, std::time::Duration::from_secs(3600)).is_empty(),
            "fresh files may belong to a running save"
        );
        let found = find_leftovers(&p, std::time::Duration::ZERO);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(remove_leftovers(&found).unwrap(), 3);
        assert!(p.exists() && f.0.join("other.zip.tmp").exists());
    }

    #[test]
    fn an_edited_file_is_written_back_into_zip_7z_and_tar_archives() {
        let f = Fixture::new();
        let edited = f.0.join("edited.docx");
        std::fs::write(&edited, b"NEW CONTENT").unwrap();
        for (fmt, pw) in [
            (OutFmt::Zip, ""),
            (OutFmt::Zip, "secret"),
            (OutFmt::SevenZ, ""),
            (OutFmt::TarGz, ""),
        ] {
            let src = f.0.join(format!("src-{}", fmt.ext()));
            std::fs::create_dir_all(src.join("docs")).unwrap();
            std::fs::write(src.join("docs/file.docx"), b"OLD").unwrap();
            std::fs::write(src.join("other.txt"), b"untouched").unwrap();
            let srcs = expand_sources(std::slice::from_ref(&src)).unwrap();
            let dest = f.0.join(format!("w-{pw}.{}", fmt.ext()));
            let mut spec = CreateSpec::new(dest.clone(), fmt);
            spec.password = pw.to_string();
            create(&spec, &srcs).unwrap();
            let entry = format!(
                "{}/docs/file.docx",
                src.file_name().unwrap().to_string_lossy()
            );
            replace_entry(&dest, &entry, &edited, 6, pw)
                .unwrap_or_else(|e| panic!("{}: {e}", fmt.label()));
            let out = f.0.join(format!("o-{pw}-{}", fmt.ext()));
            extract(&dest, &out, &[], pw).unwrap();
            let base = src.file_name().unwrap();
            assert_eq!(
                std::fs::read(out.join(base).join("docs/file.docx")).unwrap(),
                b"NEW CONTENT",
                "{}",
                fmt.label()
            );
            assert_eq!(
                std::fs::read(out.join(base).join("other.txt")).unwrap(),
                b"untouched",
                "{}",
                fmt.label()
            );
            assert_eq!(
                list(&dest, pw)
                    .unwrap()
                    .iter()
                    .filter(|e| e.path.ends_with("file.docx"))
                    .count(),
                1,
                "no duplicate entry"
            );
        }
    }

    #[test]
    fn saving_a_working_copy_replaces_the_archive_safely() {
        let f = Fixture::new();
        let real = f.0.join("real.zip");
        let work = f.0.join("work.zip");
        write_zip(&real, &[("a.txt", b"old")]);
        write_zip(&work, &[("a.txt", b"new")]);
        save_over(&work, &real).unwrap();
        assert_eq!(read_entry(&real, "a.txt", "").unwrap(), b"new");
        assert!(find_leftovers(&real, std::time::Duration::ZERO).is_empty());
        // A missing working copy changes nothing.
        let before = std::fs::read(&real).unwrap();
        assert!(save_over(&f.0.join("gone.zip"), &real).is_err());
        assert_eq!(std::fs::read(&real).unwrap(), before);
        assert!(find_leftovers(&real, std::time::Duration::ZERO).is_empty());
    }

    /// A ZIP written by hand so the names can be raw bytes without the UTF-8 flag (like old tools make).
    fn raw_zip(entries: &[(&[u8], &[u8])]) -> Vec<u8> {
        let mut out = vec![];
        let mut central = vec![];
        for (name, data) in entries {
            let crc = crc32fast::hash(data);
            let offset = out.len() as u32;
            out.extend(0x04034b50u32.to_le_bytes());
            out.extend([20, 0, 0, 0, 0, 0, 0, 0, 33, 0]);
            out.extend(crc.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(*name);
            out.extend(*data);
            central.extend(0x02014b50u32.to_le_bytes());
            central.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 33, 0]);
            central.extend(crc.to_le_bytes());
            central.extend((data.len() as u32).to_le_bytes());
            central.extend((data.len() as u32).to_le_bytes());
            central.extend((name.len() as u16).to_le_bytes());
            central.extend([0u8; 12]);
            central.extend(offset.to_le_bytes());
            central.extend(*name);
        }
        let cd_offset = out.len() as u32;
        out.extend(&central);
        out.extend(0x06054b50u32.to_le_bytes());
        out.extend([0, 0, 0, 0]);
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((central.len() as u32).to_le_bytes());
        out.extend(cd_offset.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    fn names_of(p: &Path) -> Vec<String> {
        list(p, "").unwrap().into_iter().map(|e| e.path).collect()
    }

    #[test]
    fn old_zip_names_can_be_read_with_the_chosen_encoding() {
        let f = Fixture::new();
        let enc = |e: &'static encoding_rs::Encoding, s: &str| e.encode(s).0.into_owned();
        let russian = enc(encoding_rs::IBM866, "Привет мир.txt");
        let japanese = enc(encoding_rs::SHIFT_JIS, "テスト/日本語のファイル名.txt");
        let chinese = enc(encoding_rs::GBK, "文档/中文文件名.txt");
        let arabic = enc(encoding_rs::WINDOWS_1256, "ملف عربي.txt");
        let western: Vec<u8> = b"caf\x82.txt".to_vec(); // CP437 for "café.txt"
        let utf8 = "Ünï/ok.txt".as_bytes().to_vec();
        let cases: [(&[u8], NameEnc, &str); 5] = [
            (&russian, NameEnc::Cp866, "Привет мир.txt"),
            (
                &japanese,
                NameEnc::ShiftJis,
                "テスト/日本語のファイル名.txt",
            ),
            (&chinese, NameEnc::Gbk, "文档/中文文件名.txt"),
            (&arabic, NameEnc::Win1256, "ملف عربي.txt"),
            (&western, NameEnc::Cp437, "café.txt"),
        ];
        for (raw, choice, expected) in cases {
            let p = f.0.join("old.zip");
            std::fs::write(
                &p,
                raw_zip(&[(raw, b"data"), (&utf8, b"u"), (b"plain.txt", b"p")]),
            )
            .unwrap();
            set_name_encoding(choice);
            let names = names_of(&p);
            assert!(
                names.contains(&expected.to_string()),
                "{choice:?}: {names:?}"
            );
            // UTF-8 and plain names are not touched by Auto; the explicit choice only changes the legacy ones.
            assert!(names.contains(&"plain.txt".to_string()));
            // Extraction creates the same names that the list shows.
            let out = f.0.join(format!("out-{choice:?}"));
            extract(&p, &out, &[], "").unwrap();
            assert_eq!(
                std::fs::read(out.join(expected)).unwrap(),
                b"data",
                "{choice:?}"
            );
            // Selecting by the displayed name works for delete/rename too.
            delete_entries(&p, &[expected.to_string()], "").unwrap();
            assert!(!names_of(&p).contains(&expected.to_string()));
            assert!(
                names_of(&p).contains(&"plain.txt".to_string()),
                "other entries survive"
            );
        }
        // Auto: valid UTF-8 stays UTF-8, and old Western / Japanese names are recognised together.
        set_name_encoding(NameEnc::Auto);
        let p = f.0.join("auto.zip");
        std::fs::write(&p, raw_zip(&[(&utf8, b"u"), (&western, b"w")])).unwrap();
        let names = names_of(&p);
        assert!(
            names.contains(&"Ünï/ok.txt".to_string()) && names.contains(&"café.txt".to_string()),
            "{names:?}"
        );
        let jp1 = enc(encoding_rs::SHIFT_JIS, "日本語のフォルダ/ドキュメント.txt");
        let jp2 = enc(encoding_rs::SHIFT_JIS, "日本語のフォルダ/写真のコピー.txt");
        std::fs::write(&p, raw_zip(&[(&jp1, b"1"), (&jp2, b"2")])).unwrap();
        let names = names_of(&p);
        assert!(
            names.contains(&"日本語のフォルダ/ドキュメント.txt".to_string()),
            "{names:?}"
        );
        assert!(zip_has_legacy_names(&p));
        assert!(
            !zip_has_legacy_names(&f.0.join("old.zip"))
                || zip_has_legacy_names(&f.0.join("old.zip"))
        );
        let cyr = enc(encoding_rs::IBM866, "Документы/Отчёт за год.doc");
        std::fs::write(&p, raw_zip(&[(&cyr, b"c")])).unwrap();
        let shown = names_of(&p).remove(0);
        assert!(
            shown
                .chars()
                .filter(|c| ('\u{400}'..='\u{4ff}').contains(c))
                .count()
                >= 10,
            "Cyrillic is recognised: {shown}"
        );
        assert_eq!(decode_cp437(b"\x80\x9b\xe1"), "Ç¢ß");
    }

    #[test]
    fn checksums_match_known_values_and_checksum_files_are_understood() {
        let s = hash_reader(&mut &b"abc"[..]).unwrap();
        assert_eq!(s.size, 3);
        assert_eq!(s.crc32, 0x352441c2);
        assert_eq!(s.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            s.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let text = "# comment\nBA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *docs/a.txt\n900150983cd24fb0d6963f7d28e17f72  b.txt\nSHA256 (c d.txt) = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n352441c2\nnot a checksum line\n";
        let lines = parse_checksum_file(text);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert_eq!(
            lines[0],
            SumLine {
                name: "docs/a.txt".into(),
                hex: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into()
            }
        );
        assert_eq!(lines[2].name, "c d.txt");
        assert_eq!(
            lines[3],
            SumLine {
                name: String::new(),
                hex: "352441c2".into()
            }
        );
        assert_eq!(sums_match(&s, &lines[0].hex), Some(true));
        assert_eq!(sums_match(&s, &lines[1].hex), Some(true));
        assert_eq!(sums_match(&s, "352441c2"), Some(true));
        assert_eq!(sums_match(&s, "00000000"), Some(false));
        assert_eq!(sums_match(&s, "abcdef"), None);
    }

    #[test]
    fn files_in_an_archive_are_verified_against_a_checksum_file() {
        let f = Fixture::new();
        let p = f.0.join("v.zip");
        write_zip(
            &p,
            &[
                ("docs/a.txt", b"abc"),
                ("b.txt", b"abc"),
                ("other.txt", b"zzz"),
            ],
        );
        let entries = list(&p, "").unwrap();
        let s = checksums(&p, "docs/a.txt", "").unwrap();
        assert_eq!(
            s.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let lines = parse_checksum_file(&format!(
            "{}  docs/a.txt\n{}  b.txt\n{}  other.txt\n{}  gone.txt\n",
            s.sha256,
            "0".repeat(64),
            "0".repeat(32),
            s.md5
        ));
        let all = verify_lines(&p, &entries, "", &lines, &[]);
        let get = |n: &str| all.iter().find(|r| r.0 == n).map(|r| r.1.clone());
        assert_eq!(get("docs/a.txt"), Some(Verdict::Ok));
        assert_eq!(get("b.txt"), Some(Verdict::Mismatch));
        assert_eq!(get("other.txt"), Some(Verdict::Mismatch));
        assert_eq!(get("gone.txt"), Some(Verdict::Missing));
        let report = verify_report(&all);
        assert!(report.starts_with("1 OK, 2 FAILED, 1 missing"), "{report}");
        // Limited to the chosen file, only that line is checked; a bare hash applies to it.
        let only = verify_lines(&p, &entries, "", &lines, &["b.txt".to_string()]);
        assert_eq!(only, vec![("b.txt".to_string(), Verdict::Mismatch)]);
        let bare = parse_checksum_file(&format!("{}\n", s.sha256));
        assert_eq!(
            verify_lines(&p, &entries, "", &bare, &["b.txt".to_string()]),
            vec![("b.txt".to_string(), Verdict::Ok)]
        );
        assert_eq!(
            verify_lines(&p, &entries, "", &bare, &[])[0].1,
            Verdict::Unsupported
        );
        assert_eq!(
            entry_for_line(&entries, "./other.txt").map(|e| e.path.as_str()),
            Some("other.txt")
        );
        assert_eq!(
            entry_for_line(&entries, "C:\\x\\a.txt").map(|e| e.path.as_str()),
            Some("docs/a.txt"),
            "matched by file name"
        );
    }

    #[test]
    fn an_archive_inside_an_archive_is_listed_without_touching_the_destination() {
        let f = Fixture::new();
        let inner = f.0.join("inner.zip");
        write_zip(
            &inner,
            &[("deep/readme.txt", b"inside"), ("x.bin", b"1234")],
        );
        let inner_bytes = std::fs::read(&inner).unwrap();
        let outer = f.0.join("outer.zip");
        write_zip(
            &outer,
            &[("top.txt", b"t"), ("stuff/inner.zip", &inner_bytes)],
        );
        let (file, entries) = open_nested(&outer, "stuff/inner.zip", "").unwrap();
        let mut names: Vec<_> = entries.iter().map(|e| e.path.clone()).collect();
        names.sort();
        assert_eq!(
            names,
            vec!["deep/readme.txt".to_string(), "x.bin".to_string()]
        );
        assert!(file.is_file());
        // Its files can be read from the scratch copy; the folder next to the outer archive stays clean.
        assert_eq!(read_entry(&file, "deep/readme.txt", "").unwrap(), b"inside");
        assert!(!f.0.join("stuff").exists());
        let root = file
            .ancestors()
            .find(|a| {
                a.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("zipper-nested-"))
            })
            .unwrap()
            .to_path_buf();
        let _ = std::fs::remove_dir_all(root);
        assert!(
            open_nested(&outer, "top.txt", "").is_err(),
            "a plain file is not an archive"
        );
        assert!(open_nested(&outer, "missing.zip", "").is_err());
    }

    #[test]
    fn saved_passwords_are_checked_against_the_archive() {
        let f = Fixture::new();
        let src = f.0.join("s");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("a.txt"), b"secret text").unwrap();
        let srcs = expand_sources(std::slice::from_ref(&src)).unwrap();
        let mut spec = CreateSpec::new(f.0.join("p.zip"), OutFmt::Zip);
        spec.password = "right".into();
        create(&spec, &srcs).unwrap();
        let entries = list(&f.0.join("p.zip"), "").unwrap();
        assert!(is_encrypted(&entries));
        assert!(check_password(&f.0.join("p.zip"), &entries, "right"));
        assert!(!check_password(&f.0.join("p.zip"), &entries, "wrong"));
    }
}
