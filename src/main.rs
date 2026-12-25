#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
#![allow(deprecated)] // egui renamed some panel/ui calls; the old names still work and are kept until the next egui upgrade

mod app;
mod archive;
mod crash;
mod create;
mod demo;
mod extra;
mod extraction;
mod icons;
mod preview;
mod progress;
mod shell;
mod stream_edit;
mod udf;
mod ui;
mod update;
mod util;
mod vault;

#[cfg(test)]
mod app_tests;

use icons::Icon;

use archive::Entry;
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use ui::theme::*;
use ui::widgets::*;
use util::*;

struct Row {
    name: String,
    full: String,
    is_dir: bool,
    size: u64,
    packed: Option<u64>,
    modified: String,
    crc: Option<u32>,
    enc: bool,
}

/// A long operation running on a background thread.
struct Job {
    title: String,
    progress: Arc<progress::Control>,
    background: bool,
    rx: mpsc::Receiver<JobOut>,
    start: Instant,
}

enum JobOut {
    Msg(Result<String, String>),
    Extract(Result<extraction::Report, String>, bool, bool),
    Edit(Result<String, String>, Option<String>),
    Test(Result<(), String>),
    Preview(Result<(String, Vec<u8>, u64), String>),
    PreviewImage(Result<PreviewPicture, String>),
    Open(Result<PathBuf, String>),
    Created(Result<Vec<PathBuf>, String>),
    Opened(PathBuf, String, Result<Vec<Entry>, String>),
    Updated(PathBuf, String, Result<String, String>),
    Batch(Vec<extraction::BatchItem>),
    Nested(String, Result<(PathBuf, Vec<Entry>), String>),
    Sums(Result<Vec<(String, archive::Sums)>, String>),
    Verified(Result<String, String>),
    Update(Result<update::Outcome, String>),
}

impl JobOut {
    fn error(&self) -> Option<&str> {
        match self {
            Self::Msg(r) | Self::Edit(r, _) => r.as_ref().err(),
            Self::Extract(r, _, _) => r.as_ref().err(),
            Self::Test(r) => r.as_ref().err(),
            Self::Preview(r) => r.as_ref().err(),
            Self::PreviewImage(r) => r.as_ref().err(),
            Self::Open(r) => r.as_ref().err(),
            Self::Created(r) => r.as_ref().err(),
            Self::Opened(_, _, r) => r.as_ref().err(),
            Self::Updated(_, _, r) => r.as_ref().err(),
            Self::Nested(_, r) => r.as_ref().err(),
            Self::Sums(r) => r.as_ref().err(),
            Self::Verified(r) => r.as_ref().err(),
            Self::Update(r) => r.as_ref().err(),
            Self::Batch(_) => return None,
        }
        .map(String::as_str)
    }

    #[cfg(test)]
    fn failed(&self) -> bool {
        self.error().is_some()
    }
}

/// A decoded preview picture: name, width, height, RGBA pixels, note, and the PDF it came from (if any).
type PreviewPicture = (String, usize, usize, Vec<u8>, String, Option<PdfInfo>);

/// A PDF being previewed page by page: the whole file stays in memory so a page can be drawn on demand.
#[derive(Clone)]
struct PdfInfo {
    bytes: Arc<Vec<u8>>,
    page: usize,
    count: usize,
}

/// A menu action (`--extract-here a.zip`, `--compress-zip folder`) running in its own small window.
struct CliState {
    verb: shell::Verb,
    paths: Vec<PathBuf>,
    started: bool,
    password: String,
}

/// A file opened from the archive by double-click; if the app it was opened in saves a change,
/// the person is asked whether to put it back.
struct Watch {
    file: PathBuf,
    entry: String,
    archive: PathBuf,
    password: String,
    seen: (std::time::SystemTime, u64),
    last: (std::time::SystemTime, u64),
}

/// The outer archive's view, kept while an archive inside it is open (read-only).
struct SavedView {
    path: Option<PathBuf>,
    source: Option<PathBuf>,
    entries: Vec<Entry>,
    cwd: Vec<String>,
    base: Vec<String>,
    back: Vec<Vec<String>>,
    fwd: Vec<Vec<String>>,
    selected: HashSet<String>,
    expanded: HashSet<String>,
    password: String,
    undo: Vec<PathBuf>,
    redo: Vec<PathBuf>,
    saved_depth: usize,
    filter: String,
    force_locked: bool,
    banner_dismissed: bool,
    test_blocked: bool,
}

/// One level of "archive inside an archive".
struct NestedFrame {
    parent_name: String,
    label: String,
    temp_root: PathBuf,
    saved: SavedView,
}

/// Re-runs an operation that a safety limit stopped, after the person chose "Allow once".
type Retry = Box<dyn Fn(&mut App)>;

struct App {
    path: Option<PathBuf>,
    entries: Vec<Entry>,
    cwd: Vec<String>,
    back: Vec<Vec<String>>,
    fwd: Vec<Vec<String>>,
    selected: HashSet<String>,
    filter: String,
    status: String,
    error: bool,
    frames: u32,
    shot: Option<String>,
    password: String,
    level_idx: usize,
    dialog: Dialog,
    in1: String,
    in2: String,
    sort_col: usize,
    sort_asc: bool,
    expanded: HashSet<String>,
    base: Vec<String>,
    source: Option<PathBuf>,
    undo: Vec<PathBuf>,
    redo: Vec<PathBuf>,
    saved_depth: usize,
    snap_n: u32,
    fmt_idx: usize,
    recent: Vec<PathBuf>,
    destinations: Vec<PathBuf>,
    extract_destination: String,
    extract_policy: extraction::Conflict,
    extract_open: bool,
    extract_smart: bool,
    batch_files: Vec<PathBuf>,
    batch_dest: Option<PathBuf>,
    batch_summary: String,
    nested: Vec<NestedFrame>,
    sums_text: Vec<(String, archive::Sums)>,
    sums_msg: String,
    save_pw: bool,
    vault: vault::Vault,
    saved_list: Vec<vault::Saved>,
    name_enc: archive::NameEnc,
    legacy_names: bool,
    preview_zoom: f32,
    preview_pdf: Option<PdfInfo>,
    update_msg: String,
    update_url: Option<String>,
    last_destination: Option<PathBuf>,
    preview: Option<(String, Body)>,
    quit: bool,
    banner_dismissed: bool,
    test_blocked: bool,
    force_locked: bool,
    pending_open: Option<PathBuf>,
    create: Option<create::CreateDialog>,
    rar_enabled: bool,
    add_folder: bool,
    retry: Option<Retry>,
    cli: Option<CliState>,
    watches: Vec<Watch>,
    open_map: std::collections::HashMap<PathBuf, (PathBuf, String, String)>,
    update_idx: Option<usize>,
    macro_ok: bool,
    last_watch_check: Instant,
    // Only the Windows-only Settings > Integration section reads these.
    #[cfg_attr(not(windows), allow(dead_code))]
    shell_menu: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    shell_assoc: bool,
    limit_msg: String,
    leftovers: Vec<PathBuf>,
    leftover_asked: HashSet<PathBuf>,
    limits_on: bool,
    max_ratio: u64,
    motw_on: bool,
    job: Option<Job>,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Extract(bool),
    Test,
    View,
    OpenFile,
    Unlock,
    Open,
    Checksums,
}

enum Body {
    Text(egui::text::LayoutJob),
    Hex(String),
    Image {
        tex: egui::TextureHandle,
        w: f32,
        h: f32,
        note: String,
    },
    Msg(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    None,
    Password(Act),
    SetPassword,
    Split,
    ConfirmDelete,
    Extract(bool),
    Help,
    Settings,
    SaveAs,
    Rename,
    NewFolder,
    AddChoice,
    Leftovers,
    LimitHit,
    UpdateArchive,
    Batch,
    BatchSummary,
    Checksums,
    MacroWarn,
    ConfirmClose,
}

fn app_icon() -> egui::IconData {
    icon_rgba(64)
}

/// The program icon drawn at `n` x `n` pixels.
fn icon_rgba(n: usize) -> egui::IconData {
    let k = n as f32 / 64.0;
    let mut px = vec![0u8; n * n * 4];
    let seg = |x: f32, y: f32, a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
    };
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = ((x as f32 + 0.5) / k, (y as f32 + 0.5) / k);
            let r = 14.0;
            let (cx, cy) = (fx.clamp(r, 64.0 - r), fy.clamp(r, 64.0 - r));
            if ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() <= r {
                let z = seg(fx, fy, (19.0, 20.0), (45.0, 20.0)) < 3.2
                    || seg(fx, fy, (45.0, 20.0), (19.0, 44.0)) < 3.2
                    || seg(fx, fy, (19.0, 44.0), (45.0, 44.0)) < 3.2;
                let c = if z {
                    [255, 255, 255, 255]
                } else {
                    [37, 99, 235, 255]
                };
                let i = (y * n + x) * 4;
                px[i..i + 4].copy_from_slice(&c);
            }
        }
    }
    egui::IconData {
        rgba: px,
        width: n as u32,
        height: n as u32,
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    crash::install();
    if args.iter().any(|a| a == "--crash-test") {
        // Used by the automated test and by support: proves the crash report works.
        panic!("crash test requested with --crash-test");
    }
    if let Some(i) = args.iter().position(|a| a == "--write-icon") {
        // Release packaging: writes the app icon as a PNG (default 256 pixels).
        let size: u32 = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(256);
        let icon = icon_rgba(size as usize);
        let ok = args.get(i + 1).is_some_and(|p| {
            image::save_buffer(p, &icon.rgba, size, size, image::ColorType::Rgba8).is_ok()
        });
        std::process::exit(if ok { 0 } else { 1 });
    }
    // Run by the Windows installer for the ticked tasks: `--register-shell [--menu] [--assoc]`.
    if let Some((menu, assoc)) = shell::parse_register(&args) {
        #[cfg(windows)]
        {
            let result = std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|exe| shell::register(menu, assoc, shell::CLASSES, &exe));
            shell::notify_changed();
            if let Err(e) = result {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        let _ = (menu, assoc);
        return Ok(());
    }
    // Run by the Windows uninstaller: take the right-click menu and file associations out of the registry.
    if args.iter().any(|a| a == "--unregister-shell") {
        #[cfg(windows)]
        {
            shell::remove_all(shell::CLASSES);
            shell::notify_changed();
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--extract-one") {
        // test helper: --extract-one <archive> <dest-folder> <entry-path>
        let t = std::time::Instant::now();
        let r = archive::extract(
            &PathBuf::from(&args[i + 1]),
            &PathBuf::from(&args[i + 2]),
            &[args[i + 3].clone()],
            "",
        );
        println!("extract-one: {:?} in {:?}", r, t.elapsed());
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--list") {
        match archive::list(&PathBuf::from(&args[i + 1]), "") {
            Ok(v) => {
                for e in v.iter().filter(|e| !e.is_dir) {
                    println!("{} | size {} | packed {:?}", e.path, e.size, e.packed);
                }
            }
            Err(e) => println!("ERR {e}"),
        }
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--read") {
        // test helper: --read <archive> <entry-path> [password]
        let pw = args.get(i + 3).cloned().unwrap_or_default();
        let r = archive::read_entry(&PathBuf::from(&args[i + 1]), &args[i + 2], &pw);
        println!("read: {:?}", r.map(|b| b.len()));
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--mkvol") {
        // test helper: make a multi-part RAR set from a folder  --mkvol <folder> <first.part1.rar>
        let (dir, first) = (PathBuf::from(&args[i + 1]), PathBuf::from(&args[i + 2]));
        let ver = match args.get(i + 3).map(|s| s.as_str()) {
            Some("rar30") => rars::ArchiveVersion::Rar30,
            Some("rar20") => rars::ArchiveVersion::Rar20,
            Some("rar15") => rars::ArchiveVersion::Rar15,
            _ => rars::ArchiveVersion::Rar50,
        };
        let mut b = rars::Builder::new(ver).volume_size(Some(60_000));
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            b.add_path(&p, p.file_name().unwrap().to_string_lossy().as_bytes())
                .unwrap();
        }
        let r = b.write_volumes_to_path(&first, true, &rars::WriterResources::default(), None);
        println!("{:?}", r);
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        let (src, dest) = (PathBuf::from(&args[i + 1]), PathBuf::from(&args[i + 2]));
        println!(
            "list: {:?}",
            archive::list(&src, "").map(|v| v.iter().map(|e| e.path.clone()).collect::<Vec<_>>())
        );
        println!("test: {:?}", archive::test(&src, ""));
        println!("extract: {:?}", archive::extract(&src, &dest, &[], ""));
        if args.get(i + 3).map(|s| s == "ops").unwrap_or(false) {
            let ops = dest.with_extension("ops.zip");
            let _ = std::fs::copy(&src, &ops);
            println!(
                "add: {:?}",
                archive::add_files(&ops, std::slice::from_ref(&src), "docs/", 6, "")
            );
            println!(
                "delete: {:?}",
                archive::delete_entries(&ops, &["notes.txt".to_string()], "")
            );
            println!("encrypt: {:?}", archive::encrypt_zip(&ops, "pw", 6, ""));
            println!(
                "list: {:?}",
                archive::list(&ops, "pw").map(|v| v
                    .iter()
                    .map(|e| (e.path.clone(), e.encrypted))
                    .collect::<Vec<_>>())
            );
            println!("test no pw: {:?}", archive::test(&ops, ""));
            println!("test pw: {:?}", archive::test(&ops, "pw"));
            println!(
                "extract pw: {:?}",
                archive::extract(&ops, &dest.join("ops"), &[], "pw")
            );
            println!("split: {:?}", archive::split(&ops, 1));
            let plain = dest.with_extension("plain.zip");
            let _ = std::fs::copy(&src, &plain);
            println!(
                "rename: {:?}",
                archive::rename_entry(&plain, "Reports", "Docs", "")
            );
            println!("mkdir: {:?}", archive::make_dir(&plain, "New", ""));
            println!(
                "list: {:?}",
                archive::list(&plain, "")
                    .map(|v| v.iter().map(|e| e.path.clone()).collect::<Vec<_>>())
            );
            println!(
                "read: {:?}",
                archive::read_entry(&plain, "notes.txt", "").map(|b| b.len())
            );
            for f in [
                archive::OutFmt::Rar,
                archive::OutFmt::SevenZ,
                archive::OutFmt::TarGz,
                archive::OutFmt::TarLz4,
            ] {
                let e = dest.with_extension(format!("edit.{}", f.ext()));
                let _ = archive::convert(&src, "", &e, f);
                println!(
                    "[{}] add: {:?}",
                    f.label(),
                    archive::add_files(&e, std::slice::from_ref(&src), "docs/", 6, "")
                );
                println!(
                    "[{}] rename: {:?}",
                    f.label(),
                    archive::rename_entry(&e, "Reports", "Papers", "")
                );
                println!(
                    "[{}] mkdir: {:?}",
                    f.label(),
                    archive::make_dir(&e, "New", "")
                );
                println!(
                    "[{}] delete: {:?}",
                    f.label(),
                    archive::delete_entries(&e, &["notes.txt".to_string()], "")
                );
                println!(
                    "[{}] list: {:?}",
                    f.label(),
                    archive::list(&e, "")
                        .map(|v| v.iter().map(|x| x.path.clone()).collect::<Vec<_>>())
                );
                println!("[{}] test: {:?}", f.label(), archive::test(&e, ""));
                if f == archive::OutFmt::Rar {
                    println!("[RAR] encrypt: {:?}", archive::encrypt_zip(&e, "pw", 6, ""));
                    println!(
                        "[RAR] list no pw: {:?}",
                        archive::list(&e, "").map(|v| v
                            .iter()
                            .map(|x| (x.path.clone(), x.encrypted))
                            .collect::<Vec<_>>())
                    );
                    println!("[RAR] test pw: {:?}", archive::test(&e, "pw"));
                    println!(
                        "[RAR] extract pw: {:?}",
                        archive::extract(&e, &dest.join("rarx"), &[], "pw")
                    );
                }
            }
            for f in archive::OutFmt::ALL {
                let out = dest.with_extension(format!("conv.{}", f.ext()));
                let r = archive::convert(&src, "", &out, f);
                println!(
                    "convert {}: {:?} -> {:?}",
                    f.label(),
                    r,
                    archive::list(&out, "").map(|v| v.len())
                );
            }
        }
        return Ok(());
    }
    let shot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1).cloned());
    // Right-click menu actions: several selected items start several processes; the first one
    // collects them all and the others just hand over their path and exit.
    let demo = demo::parse(&args);
    let cli = shell::parse(&args);
    #[cfg(windows)]
    let cli = {
        match cli {
            Some(shell::Cli::Run(v, p)) => match shell::gather(v.flag(), p) {
                Some(all) => Some(shell::Cli::Run(v, all)),
                None => return Ok(()),
            },
            Some(shell::Cli::Add(p)) => match shell::gather("--add", p) {
                Some(all) => Some(shell::Cli::Add(all)),
                None => return Ok(()),
            },
            other => other,
        }
    };
    let small = matches!(cli, Some(shell::Cli::Run(..)));
    let mut vb = if small {
        egui::ViewportBuilder::default()
            .with_inner_size([560.0, 360.0])
            .with_min_inner_size([420.0, 300.0])
            .with_icon(std::sync::Arc::new(app_icon()))
            .with_title("Zipper-R")
    } else {
        egui::ViewportBuilder::default()
            .with_inner_size([1260.0, 780.0])
            .with_min_inner_size([1180.0, 600.0])
            .with_icon(std::sync::Arc::new(app_icon()))
            .with_title("Zipper-R")
            .with_decorations(false)
    };
    if shot.is_some() {
        vb = vb.with_active(false);
        #[cfg(windows)]
        {
            vb = vb.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let opts = eframe::NativeOptions {
        viewport: vb,
        ..Default::default()
    };
    let first = match &cli {
        Some(shell::Cli::Open(p)) => Some(p.clone()),
        Some(_) => None,
        None => args
            .iter()
            .skip(1)
            .find(|a| !a.starts_with("--") && Some(*a) != shot.as_ref())
            .map(PathBuf::from),
    };
    let _ = Vec2::ZERO;
    eframe::run_native(
        "Zipper-R",
        opts,
        Box::new(move |cc| {
            DARK.store(
                (shot.is_none() && load_dark()) || std::env::args().any(|a| a == "--dark"),
                std::sync::atomic::Ordering::Relaxed,
            );
            apply_theme(&cc.egui_ctx);
            let mut app = App::new(
                shot,
                if demo.is_some() {
                    demo::recent_names()
                } else {
                    load_recent()
                },
            );
            progress::set_limits(app.limits_on, app.max_ratio);
            extraction::set_motw(app.motw_on);
            if let Some(dir) = config_dir().filter(|_| demo.is_none()) {
                match std::fs::read_to_string(dir.join("destinations.txt")) {
                    Ok(text) => {
                        app.destinations = text
                            .lines()
                            .map(PathBuf::from)
                            .filter(|p| p.is_dir())
                            .take(8)
                            .collect()
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => app.fail(format!("Could not load recent destinations: {e}")),
                }
            }
            if let Some(p) = first {
                app.open(p);
            }
            // Documentation pictures: open a made-up archive (see demo.rs).
            if let Some(mode) = demo
                && mode != demo::Mode::Empty
            {
                let sample = PathBuf::from("shots").join("sample.zip");
                if demo::write_sample(&sample).is_ok() {
                    app.open(sample);
                }
            }
            match cli.clone() {
                Some(shell::Cli::Run(verb, paths)) => {
                    app.cli = Some(CliState {
                        verb,
                        paths,
                        started: false,
                        password: String::new(),
                    });
                }
                Some(shell::Cli::Add(paths)) => app.new_archive(paths),
                _ => {}
            }
            Ok(Box::new(app))
        }),
    )
}
