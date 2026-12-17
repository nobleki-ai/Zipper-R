#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod archive;
mod extra;
mod extraction;
mod icons;
mod progress;
mod udf;
use icons::Icon;

use archive::Entry;
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn dk() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}
fn pick(l: (u8, u8, u8), d: (u8, u8, u8)) -> Color32 {
    let c = if dk() { d } else { l };
    Color32::from_rgb(c.0, c.1, c.2)
}
fn ink() -> Color32 { pick((17, 24, 39), (229, 231, 235)) }
fn muted() -> Color32 { pick((107, 114, 128), (148, 157, 171)) }
fn ln() -> Color32 { pick((229, 231, 235), (50, 58, 72)) }
fn bg() -> Color32 { pick((255, 255, 255), (22, 27, 36)) }
fn side() -> Color32 { pick((250, 250, 251), (18, 22, 30)) }
fn hilite() -> Color32 { pick((219, 234, 254), (30, 50, 92)) }
fn soft() -> Color32 { pick((243, 244, 246), (36, 43, 56)) }
fn hov() -> Color32 { pick((249, 250, 251), (28, 34, 45)) }
fn dis() -> Color32 { pick((190, 190, 190), (86, 94, 108)) }
fn onhi() -> Color32 { pick((30, 58, 138), (191, 219, 254)) }
fn soft_fg() -> Color32 { pick((75, 85, 99), (190, 198, 210)) }
fn lav() -> Color32 { pick((243, 240, 255), (38, 31, 66)) }
fn lav_b() -> Color32 { pick((221, 214, 254), (78, 62, 130)) }
fn lav_i() -> Color32 { pick((233, 228, 255), (60, 48, 105)) }
fn purple_d() -> Color32 { pick((76, 29, 149), (216, 200, 255)) }
const HDR: Color32 = Color32::from_rgb(17, 24, 39);
const BLUE: Color32 = Color32::from_rgb(37, 99, 235);
const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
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
    Open(Result<PathBuf, String>),
}

impl JobOut {
    fn error(&self) -> Option<&str> {
        match self {
            Self::Msg(r) | Self::Edit(r, _) => r.as_ref().err(),
            Self::Extract(r, _, _) => r.as_ref().err(),
            Self::Test(r) => r.as_ref().err(),
            Self::Preview(r) => r.as_ref().err(),
            Self::Open(r) => r.as_ref().err(),
        }.map(String::as_str)
    }

    #[cfg(test)]
    fn failed(&self) -> bool { self.error().is_some() }
}

fn launch_default(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        launch_windows_with(path, |file| {
            // Pass the document directly to its file association, not Explorer's folder parser.
            unsafe {
                windows_sys::Win32::UI::Shell::ShellExecuteW(
                    std::ptr::null_mut(),
                    windows_sys::w!("open"),
                    file.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                ) as isize
            }
        })
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        let mut c = std::process::Command::new("open");
        #[cfg(not(target_os = "macos"))]
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
fn launch_windows_with(path: &Path, open: impl FnOnce(&[u16]) -> isize) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    if !path.metadata().map_err(|e| format!("{}: {e}", path.display()))?.is_file() {
        return Err("The extracted item is not a file".into());
    }
    let mut file: Vec<u16> = path.as_os_str().encode_wide().collect();
    if file.contains(&0) {
        return Err("The file name contains an invalid null character".into());
    }
    file.push(0);
    let result = open(&file);
    if result > 32 {
        Ok(())
    } else if result == 31 || result == 27 {
        Err("Windows has no usable default app for this file type. Choose one in Settings > Apps > Default apps".into())
    } else {
        Err(format!("Windows could not open {} (shell error {result})", path.display()))
    }
}

#[cfg(all(test, windows))]
mod file_open_tests {
    use super::*;

    #[test]
    fn windows_opener_passes_the_exact_file_path_without_command_line_quoting() {
        let path = std::env::current_dir().unwrap().join("target").join(format!("readme \u{00e9} & sample-{}.txt", std::process::id()));
        std::fs::write(&path, "readme").unwrap();
        let result = launch_windows_with(&path, |wide| {
            let decoded = String::from_utf16(&wide[..wide.len() - 1]).unwrap();
            assert_eq!(Path::new(&decoded), path);
            assert_eq!(wide.last(), Some(&0));
            33
        });
        std::fs::remove_file(path).unwrap();
        result.unwrap();
    }

    #[test]
    fn windows_opener_reports_association_failures_instead_of_claiming_success() {
        let path = std::env::current_exe().unwrap();
        let error = launch_windows_with(&path, |_| 31).unwrap_err();
        assert!(error.contains("default app"));
        assert!(launch_windows_with(&path, |_| 5).unwrap_err().contains("shell error 5"));
    }

    #[test]
    fn windows_opener_never_dispatches_a_folder_or_missing_file() {
        let dir = std::env::current_dir().unwrap();
        assert!(launch_windows_with(&dir, |_| panic!("a folder must not be opened")).is_err());
        let missing = dir.join("target").join(format!("missing-open-test-{}.mp4", std::process::id()));
        assert!(launch_windows_with(&missing, |_| panic!("a missing file must not be opened")).is_err());
    }
}

#[cfg(test)]
mod progress_ui_tests {
    use super::*;

    fn draw(ctx: &egui::Context, job: &mut Option<Job>, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut output = ctx.run_ui(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1260.0, 780.0))),
            events,
            ..Default::default()
        }, |ui| App::progress_window(job, ui.ctx()));
        output.textures_delta.clear();
        output
    }

    fn click(ctx: &egui::Context, job: &mut Option<Job>, label: &str) {
        draw(ctx, job, vec![]);
        let output = draw(ctx, job, vec![]);
        let pos = output.shapes.iter().find_map(|s| match &s.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        }).unwrap_or_else(|| panic!("button not rendered: {label}"));
        draw(ctx, job, vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE,
        }]);
        draw(ctx, job, vec![egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE,
        }]);
    }

    #[test]
    fn background_keeps_work_running_and_cancel_signals_the_worker() {
        let ctx = egui::Context::default();
        let control = progress::Control::new("Extracting files", 6, 1);
        let (tx, rx) = mpsc::channel();
        let (go, wait) = mpsc::channel();
        let worker_control = control.clone();
        let worker = std::thread::spawn(move || {
            wait.recv().unwrap();
            tx.send(progress::run(worker_control, || {
                JobOut::Msg(progress::copy("readme.txt", 6, &mut &b"readme"[..], std::io::sink()).map(|_| "Done".into()).map_err(|e| e.to_string()))
            })).unwrap();
        });
        let mut job = Some(Job { title: "Extracting".into(), progress: control.clone(), background: false, rx, start: Instant::now() });
        click(&ctx, &mut job, "Run in background");
        assert!(job.as_ref().unwrap().background);
        assert!(!control.cancel.is_cancelled());
        go.send(()).unwrap();
        let result = job.as_ref().unwrap().rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!result.failed());
        assert_eq!(control.snapshot().done, 6);
        worker.join().unwrap();
        job.as_mut().unwrap().background = false;
        click(&ctx, &mut job, "Cancel");
        assert!(control.cancel.is_cancelled());
        assert!(progress::run(control, progress::check).is_err());
    }
}

#[cfg(test)]
mod extraction_ui_tests {
    use super::*;

    #[test]
    fn extraction_opens_options_with_safe_defaults_without_starting_work() {
        let mut app = App::new(None, vec![]);
        app.path = Some(PathBuf::from("sample.zip"));
        app.entries.push(Entry { path: "readme.txt".into(), size: 8, ..Default::default() });
        app.selected.insert("readme.txt".into());
        app.destinations.push(PathBuf::from("target"));
        app.extract(true);
        assert!(app.dialog == Dialog::Extract(true));
        assert!(app.extract_policy == extraction::Conflict::Skip);
        assert!(!app.extract_open);
        assert!(app.job.is_none());
        assert_eq!(app.extract_destination, "target");
        assert!(app.selected.contains("readme.txt"));
        let ctx = egui::Context::default();
        let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1260.0, 780.0))), ..Default::default() };
        let mut first = ctx.run_ui(input(), |ui| app.dialogs(ui.ctx()));
        first.textures_delta.clear();
        let mut output = ctx.run_ui(input(), |ui| app.dialogs(ui.ctx()));
        output.textures_delta.clear();
        let labels: Vec<_> = output.shapes.iter().filter_map(|s| match &s.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        }).collect();
        assert!(labels.iter().any(|text| text.contains("Skip existing files")));
        assert!(labels.iter().any(|text| text.contains("Replace existing files")));
        assert!(labels.iter().any(|text| text.contains("Rename extracted files")));
        assert!(app.job.is_none());
    }
}

#[cfg(test)]
mod password_tests {
    use super::*;

    fn encrypted_app() -> App {
        let mut app = App::new(None, vec![]);
        app.path = Some(PathBuf::from("encrypted.rar"));
        app.entries.push(Entry { path: "readme.txt".into(), encrypted: true, ..Default::default() });
        app.selected.insert("readme.txt".into());
        app
    }

    #[test]
    fn entering_password_readies_archive_without_testing_or_changing_selection() {
        let mut app = encrypted_app();
        app.test_blocked = true;
        app.in1 = "secret".into();
        app.submit_password(Act::Unlock, &egui::Context::default());
        assert_eq!(app.password, "secret");
        assert!(app.in1.is_empty());
        assert!(app.job.is_none());
        assert!(app.dialog == Dialog::None);
        assert!(app.selected.contains("readme.txt"));
        assert!(!app.needs_password());
        assert!(!app.test_blocked);
    }

    #[test]
    fn operations_prompt_only_when_requested_and_empty_password_does_not_start_work() {
        let mut app = encrypted_app();
        let ctx = egui::Context::default();
        assert!(app.dialog == Dialog::None);
        app.extract(false);
        assert!(app.dialog == Dialog::Password(Act::Extract(false)));
        assert!(app.job.is_none());
        app.dialog = Dialog::None;
        app.view(&ctx);
        assert!(app.dialog == Dialog::Password(Act::View));
        app.submit_password(Act::View, &ctx);
        assert!(app.dialog == Dialog::Password(Act::View));
        assert!(app.job.is_none());
        assert!(app.error);
        app.in1 = "secret".into();
        app.submit_password(Act::View, &ctx);
        let preview = app.job.take().expect("password should resume only the requested preview");
        assert_eq!(preview.title, "Preparing preview");
        preview.rx.recv_timeout(Duration::from_secs(5)).unwrap();
        app.password.clear();
        app.dialog = Dialog::None;
        app.test();
        assert!(app.dialog == Dialog::Password(Act::Test));
        app.in1 = "secret".into();
        app.submit_password(Act::Test, &ctx);
        let job = app.job.take().expect("explicit Test should start a test");
        assert_eq!(job.title, "Testing archive");
        job.rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}

fn fmt_dur(secs: f32) -> String {
    let s = secs as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn is_risky(ext: &str) -> bool {
    ["exe", "msi", "bat", "cmd", "com", "scr", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "jar", "lnk", "reg", "dll", "sh", "app", "pif", "cpl", "msc", "appx", "msix"].contains(&ext)
}

const TEXT_EXTS: &[&str] = &[
    "txt", "md", "log", "csv", "tsv", "json", "xml", "html", "htm", "css", "js", "ini", "cfg", "conf", "toml", "yaml", "yml", "rs", "py", "c", "h", "cpp", "hpp", "java", "cs", "go", "rb", "php", "sh", "bat", "cmd", "ps1", "sql", "tex", "srt", "vtt", "nfo", "readme", "license",
];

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
    last_destination: Option<PathBuf>,
    preview: Option<(String, Body)>,
    quit: bool,
    banner_dismissed: bool,
    test_blocked: bool,
    force_locked: bool,
    pending_open: Option<PathBuf>,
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
}

enum Body {
    Text(String),
    Image(egui::TextureHandle, f32, f32),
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
    ConfirmClose,
}

fn human(n: u64) -> String {
    let mut f = n as f64;
    for u in ["B", "KB", "MB", "GB"] {
        if f < 1024.0 {
            return if u == "B" { format!("{n} B") } else if f >= 10.0 { format!("{:.0} {u}", f) } else { format!("{:.1} {u}", f) };
        }
        f /= 1024.0;
    }
    format!("{:.1} TB", f)
}

fn type_of(name: &str, is_dir: bool) -> String {
    if is_dir {
        return "Folder".into();
    }
    let ext = name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xls" => "Excel".into(),
        "docx" | "doc" => "Word".into(),
        "pptx" | "ppt" => "PowerPoint".into(),
        "pdf" => "PDF".into(),
        "py" => "Python".into(),
        "cmd" | "bat" | "sh" | "ps1" => "Script".into(),
        "exe" | "msi" => "Application".into(),
        "dll" => "Library".into(),
        "csv" => "CSV".into(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" => "Image".into(),
        "txt" | "md" | "log" => "Text".into(),
        "zip" | "rar" | "7z" | "tar" | "gz" => "Archive".into(),
        "" => "No extension".into(),
        e => e.to_uppercase(),
    }
}

fn home(sub: &str) -> Option<PathBuf> {
    let h = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(h).join(sub))
}

fn launch_folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() { return Err("The destination folder no longer exists".into()); }
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("zipper"))
}

fn recent_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("recent.txt"))
}

fn load_recent() -> Vec<PathBuf> {
    recent_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.lines().map(PathBuf::from).filter(|p| p.exists()).take(8).collect())
        .unwrap_or_default()
}

fn load_dark() -> bool {
    config_dir()
        .and_then(|d| std::fs::read_to_string(d.join("settings.txt")).ok())
        .map(|s| s.lines().any(|l| l.trim() == "dark=1"))
        .unwrap_or(false)
}

fn save_dark(on: bool) {
    if let Some(d) = config_dir() {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("settings.txt"), if on { "dark=1\n" } else { "dark=0\n" });
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut v = if dk() { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, ln());
    v.panel_fill = bg();
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 30.0;
    });
}

impl App {
    fn new(shot: Option<String>, recent: Vec<PathBuf>) -> Self {
        Self {
            path: None,
            entries: vec![],
            cwd: vec![],
            back: vec![],
            fwd: vec![],
            selected: HashSet::new(),
            filter: String::new(),
            status: String::new(),
            error: false,
            frames: 0,
            shot,
            password: String::new(),
            level_idx: 2,
            dialog: Dialog::None,
            in1: String::new(),
            in2: String::new(),
            source: None,
            undo: vec![],
            redo: vec![],
            saved_depth: 0,
            snap_n: 0,
            fmt_idx: 0,
            recent,
            destinations: vec![],
            extract_destination: String::new(),
            extract_policy: extraction::Conflict::Skip,
            extract_open: false,
            last_destination: None,
            preview: None,
            quit: false,
            banner_dismissed: false,
            test_blocked: false,
            force_locked: false,
            pending_open: None,
            job: None,
            sort_col: 0,
            sort_asc: true,
            expanded: HashSet::new(),
            base: vec![],
        }
    }

    fn toggle_dark(&mut self, ctx: &egui::Context) {
        let now = !dk();
        DARK.store(now, std::sync::atomic::Ordering::Relaxed);
        save_dark(now);
        apply_theme(ctx);
    }

    fn remember(&mut self, p: &PathBuf) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.clone());
        self.recent.truncate(8);
        if let Some(f) = recent_path() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let list: Vec<String> = self.recent.iter().map(|p| p.to_string_lossy().to_string()).collect();
            let _ = std::fs::write(f, list.join("\n"));
        }
    }

    fn remember_destination(&mut self, path: &Path) -> Result<(), String> {
        self.destinations.retain(|p| p != path);
        self.destinations.insert(0, path.to_path_buf());
        self.destinations.truncate(8);
        let dir = config_dir().ok_or("Could not find a settings folder to save recent destinations")?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not save recent destinations: {e}"))?;
        let content = self.destinations.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
        std::fs::write(dir.join("destinations.txt"), content).map_err(|e| format!("Could not save recent destinations: {e}"))
    }

    fn quit_now(&mut self, ctx: &egui::Context) {
        self.quit = true;
        let _ = std::fs::remove_dir_all(self.tmp_dir());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn edit(&mut self, done: String, f: impl FnOnce(&Path) -> Result<(), String> + Send + 'static) {
        self.edit_with(done, None, f);
    }

    fn edit_with(&mut self, done: String, pw_after: Option<String>, f: impl FnOnce(&Path) -> Result<(), String> + Send + 'static) {
        if self.busy() {
            return;
        }
        if let Err(e) = self.begin_edit() {
            return self.fail(e);
        }
        let p = self.path.clone().unwrap();
        self.spawn_job("Updating archive", "Rewriting archive", 0, 0, move || JobOut::Edit(f(&p).map(|_| done), pw_after));
    }

    fn busy(&mut self) -> bool {
        if self.job.is_some() {
            self.fail("Please wait — another operation is still running".into());
            true
        } else {
            false
        }
    }

    fn spawn_job(&mut self, title: &str, detail: &str, total: u64, files: usize, work: impl FnOnce() -> JobOut + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let progress = progress::Control::new(detail, total, files);
        let control = progress.clone();
        std::thread::spawn(move || {
            let out = progress::run(control, work);
            let _ = tx.send(out);
        });
        self.status.clear();
        self.job = Some(Job { title: title.to_string(), progress, background: false, rx, start: Instant::now() });
    }

    /// One line describing the running operation, for the status bar: (text, fraction, known).
    fn job_line(&self) -> Option<(String, f32, bool)> {
        let j = self.job.as_ref()?;
        let s = j.progress.snapshot();
        let frac = s.fraction();
        let mut text = if j.progress.cancel.is_cancelled() { "Cancelling...".into() } else { j.title.clone() };
        if let Some(f) = frac { text.push_str(&format!(" · {:.0}%", f * 100.0)); }
        if let Some(eta) = s.remaining() { text.push_str(&format!(" · {} left", fmt_dur(eta.as_secs_f32()))); }
        Some((text, frac.unwrap_or(0.0), frac.is_some()))
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let res = self.job.as_ref().map(|j| j.rx.try_recv());
        match res {
            Some(Ok(out)) => {
                let cancelled = self.job.take().is_some_and(|j| j.progress.cancel.is_cancelled());
                if let Some(error) = out.error().filter(|_| cancelled && !matches!(out, JobOut::Extract(..))) {
                    if matches!(out, JobOut::Edit(..)) { self.end_edit(false); }
                    self.fail(format!("Cancellation requested: {error}. Completed files were kept; an interrupted file may be incomplete."));
                } else {
                    self.apply_job(out, ctx);
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.job = None;
                self.fail("The operation stopped unexpectedly".into());
            }
            Some(Err(mpsc::TryRecvError::Empty)) => ctx.request_repaint_after(Duration::from_millis(100)),
            None => {}
        }
    }

    fn apply_job(&mut self, out: JobOut, ctx: &egui::Context) {
        match out {
            JobOut::Msg(Ok(m)) => self.ok(m),
            JobOut::Msg(Err(e)) => self.fail(e),
            JobOut::Extract(r, selected_only, open_folder) => match r {
                Ok(report) => {
                    self.last_destination = Some(report.destination.clone());
                    let message = format!("{} file(s) saved, {} skipped. Destination: {}", report.written, report.skipped, report.destination.display());
                    let saved = self.remember_destination(&report.destination);
                    let opened = if open_folder { launch_folder(&report.destination) } else { Ok(()) };
                    match (saved, opened) {
                        (Ok(()), Ok(())) => self.ok(message),
                        (saved, opened) => {
                            let mut details = vec![message];
                            if let Err(e) = saved { details.push(e); }
                            if let Err(e) = opened { details.push(format!("Could not open destination: {e}")); }
                            self.fail(details.join(". "));
                        }
                    }
                },
                Err(e) => {
                    if self.pw_err(&e) {
                        self.in1.clear();
                        self.dialog = Dialog::Password(Act::Extract(selected_only));
                    } else {
                        self.fail(format!("Extract failed: {e}"));
                    }
                }
            },
            JobOut::Edit(r, pw_after) => {
                self.end_edit(r.is_ok());
                match r {
                    Ok(m) => {
                        if let Some(p) = pw_after {
                            self.password = p;
                        }
                        self.refresh();
                        self.ok(m);
                    }
                    Err(e) => self.fail(e),
                }
            }
            JobOut::Test(r) => match r {
                Ok(()) => {
                    self.test_blocked = false;
                    self.ok("Archive is OK — no errors found".into());
                }
                Err(e) => {
                    if self.pw_err(&e) {
                        self.test_blocked = true;
                        self.fail("Last test: password required".into());
                    } else {
                        self.fail(format!("Last test: {}", e.to_lowercase()));
                    }
                }
            },
            JobOut::Preview(r) => match r {
                Ok((name, bytes, size)) => self.show_preview(ctx, name, bytes, size),
                Err(e) => {
                    if self.pw_err(&e) {
                        self.in1.clear();
                        self.dialog = Dialog::Password(Act::View);
                    } else {
                        self.fail(format!("Preview failed: {e}"));
                    }
                }
            },
            JobOut::Open(r) => match r {
                Ok(path) => match launch_default(&path) {
                    Ok(()) => self.ok(format!("Opened {} in your default app", path.file_name().unwrap_or_default().to_string_lossy())),
                    Err(e) => self.fail(format!("Could not open the file: {e}")),
                },
                Err(e) => {
                    if self.pw_err(&e) {
                        self.in1.clear();
                        self.dialog = Dialog::Password(Act::OpenFile);
                    } else {
                        self.fail(format!("Could not extract the file to open it: {e}"));
                    }
                }
            },
        }
    }

    fn progress_window(job: &mut Option<Job>, ctx: &egui::Context) {
        let Some(j) = job else { return };
        if j.background { return; }
        let s = j.progress.snapshot();
        let cancelling = j.progress.cancel.is_cancelled();
        egui::Window::new("zipper-r progress")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(490.0)
            .show(ctx, |ui| {
                ui.set_min_width(470.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&j.title).strong().size(17.0));
                });
                ui.label(RichText::new(&s.phase).size(12.5).color(muted()));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.strong("Overall progress");
                    if s.files > 0 { ui.label(format!("{} / {} files", s.finished, s.files)); }
                });
                let overall = s.fraction();
                let text = if s.total > 0 {
                    format!("{:.0}%  ·  {} / {}", overall.unwrap_or(0.0) * 100.0, human(s.done), human(s.total))
                } else if s.files > 0 {
                    format!("{} / {} files  ·  {} processed", s.finished, s.files, human(s.done))
                } else if s.done > 0 {
                    format!("{} processed  ·  total size unknown", human(s.done))
                } else { "Preparing...".into() };
                ui.add(egui::ProgressBar::new(overall.unwrap_or(0.0)).animate(overall.is_none()).text(text));
                ui.add_space(10.0);
                ui.strong("Current file");
                let file = if s.file.is_empty() { "Waiting for file data..." } else { &s.file };
                ui.add(egui::Label::new(RichText::new(file).color(muted())).truncate()).on_hover_text(file);
                let file_frac = if s.file_total > 0 { Some((s.file_done as f64 / s.file_total as f64).min(1.0) as f32) } else { None };
                let text = file_frac.map(|f| format!("{:.0}%  ·  {} / {}", f * 100.0, human(s.file_done), human(s.file_total)))
                    .unwrap_or_else(|| if s.file_done > 0 { format!("{} processed  ·  size unknown", human(s.file_done)) } else { "Waiting / decoding...".into() });
                ui.add(egui::ProgressBar::new(file_frac.unwrap_or(0.0)).animate(file_frac.is_none()).text(text));
                ui.add_space(12.0);
                let elapsed = s.started.elapsed().as_secs_f32();
                let speed = if elapsed > 0.5 { s.done as f32 / elapsed } else { 0.0 };
                ui.label(RichText::new(format!("{} elapsed  ·  {}/s", fmt_dur(j.start.elapsed().as_secs_f32()), human(speed as u64))).color(muted()));
                if let Some(eta) = s.remaining() {
                    let finish = std::time::SystemTime::now() + eta;
                    let epoch = finish.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
                    ui.label(format!("Estimated completion: {} UTC ({} remaining)", archive::fmt_epoch(epoch), fmt_dur(eta.as_secs_f32())));
                } else {
                    ui.label("Estimated completion: calculating...");
                }
                if cancelling {
                    ui.label(RichText::new("Cancelling... waiting for the current codec step to stop.").color(muted()));
                } else {
                    ui.label(RichText::new("Estimates update as data arrives; solid archives may need preparation.").size(11.5).color(muted()));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Run in background").clicked() { j.background = true; }
                    if ui.add_enabled(!cancelling, egui::Button::new("Cancel")).clicked() { j.progress.cancel.cancel(); }
                });
            });
    }

    fn show_preview(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, size: u64) {
        let ext = name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
        let body = if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp") {
            match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                    let tex = ctx.load_texture(&name, egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw()), Default::default());
                    Body::Image(tex, w as f32, h as f32)
                }
                Err(_) => Body::Msg("This image could not be decoded.".into()),
            }
        } else if !bytes[..bytes.len().min(8000)].contains(&0) && std::str::from_utf8(&bytes).is_ok() {
            let s = String::from_utf8_lossy(&bytes);
            Body::Text(s.chars().take(200_000).collect())
        } else {
            Body::Msg(format!("No preview for this kind of file ({}). Use Extract to open it.", human(size)))
        };
        self.preview = Some((name, body));
    }
    fn open_rename(&mut self) {
        if self.selected.len() != 1 {
            return self.fail("Select one item to rename".into());
        }
        let full = self.selected.iter().next().unwrap().clone();
        self.in1 = full.rsplit('/').next().unwrap_or(&full).to_string();
        self.dialog = Dialog::Rename;
    }

    fn valid_name(&mut self) -> Option<String> {
        let n = self.in1.trim().to_string();
        if n.is_empty() || n.contains('/') || n.contains('\\') {
            self.fail("Enter a name without slashes".into());
            return None;
        }
        Some(n)
    }

    fn do_rename(&mut self) {
        let Some(old) = self.selected.iter().next().cloned() else { return };
        let Some(name) = self.valid_name() else { return };
        let new = match old.rsplit_once('/') {
            Some((par, _)) => format!("{par}/{name}"),
            None => name,
        };
        if self.entries.iter().any(|e| e.path == new) {
            return self.fail("An item with that name already exists".into());
        }
        let pw = self.pw();
        self.edit("Renamed — Save to keep the change".into(), move |p| archive::rename_entry(p, &old, &new, &pw));
    }

    fn do_new_folder(&mut self) {
        let Some(name) = self.valid_name() else { return };
        let prefix = if self.cwd.is_empty() { String::new() } else { format!("{}/", self.cwd.join("/")) };
        let full = format!("{prefix}{name}");
        if self.entries.iter().any(|e| e.path == full) {
            return self.fail("An item with that name already exists".into());
        }
        let pw = self.pw();
        self.edit("Folder created — Save to keep the change".into(), move |p| archive::make_dir(p, &full, &pw));
    }

    fn view(&mut self, ctx: &egui::Context) {
        self.view_file(ctx, false);
    }

    fn view_file(&mut self, _ctx: &egui::Context, open_default: bool) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        if self.selected.len() != 1 {
            return self.fail("Select one file to preview".into());
        }
        let full = self.selected.iter().next().unwrap().clone();
        let Some(e) = self.entries.iter().find(|e| e.path == full && !e.is_dir).cloned() else {
            return self.fail("Select a file (not a folder) to preview".into());
        };
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(if open_default { Act::OpenFile } else { Act::View });
            return;
        }
        let name = full.rsplit('/').next().unwrap_or(&full).to_string();
        let ext = name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
        let is_img = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp");
        let texty = ext.is_empty() || TEXT_EXTS.contains(&ext.as_str());
        let in_app = !open_default && ((is_img && e.size <= 30 * 1024 * 1024) || (texty && e.size <= 5 * 1024 * 1024));
        let pw = self.pw();
        self.snap_n += 1;
        let n = self.snap_n;
        if in_app {
            let (size, name2) = (e.size, name.clone());
            self.spawn_job("Preparing preview", &name, e.size, 1, move || {
                JobOut::Preview(archive::read_entry(&p, &full, &pw).map(|b| (name2, b, size)))
            });
        } else {
            if is_risky(&ext) {
                return self.fail("For safety, programs and scripts aren't opened from inside an archive — extract it first".into());
            }
            let tmp = self.tmp_dir().join("open").join(n.to_string());
            self.spawn_job("Extracting to open", &name, e.size, 1, move || {
                let r = archive::extract(&p, &tmp, &[full.clone()], &pw).map(|_| tmp.join(&full));
                JobOut::Open(r)
            });
        }
    }
    fn drag_out(&mut self, frame: &eframe::Frame, items: Vec<String>) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        let tmp = match archive::extract_to_temp(&p, &items, &self.pw()) {
            Ok(t) => t,
            Err(e) => return self.fail(format!("Could not prepare files to drag: {e}")),
        };
        let files: Vec<PathBuf> = items.iter().map(|i| tmp.join(i)).collect();
        let mut png = Vec::new();
        let _ = image::RgbaImage::from_pixel(32, 32, image::Rgba([37, 99, 235, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        #[cfg(not(target_os = "linux"))]
        if let Err(e) = drag::start_drag(frame, drag::DragItem::Files(files), drag::Image::Raw(png), |_, _| {}, drag::Options::default()) {
            self.fail(format!("Dragging out failed: {e}"));
        }
        #[cfg(target_os = "linux")]
        {
            let _ = (frame, files, png);
            self.fail("Dragging files out isn't available on Linux yet — use Extract instead".into());
        }
    }

    fn open(&mut self, p: PathBuf) {
        self.open_pw(p, String::new());
    }

    fn open_pw(&mut self, p: PathBuf, pw: String) {
        if self.busy() {
            return;
        }
        match archive::list(&p, &pw) {
            Ok(mut v) => {
                v.retain(|e| !e.path.is_empty() && e.path != ".");
                self.status.clear();
                self.error = false;
                let mut tops: BTreeSet<String> = BTreeSet::new();
                for e in &v {
                    tops.insert(e.path.split('/').next().unwrap_or("").to_string());
                }
                let single = tops.len() == 1 && v.iter().any(|e| e.path.contains('/') || e.is_dir);
                self.base = if single { tops.into_iter().collect() } else { vec![] };
                self.cwd = self.base.clone();
                self.expanded.clear();
                self.entries = v;
                self.back.clear();
                self.fwd.clear();
                self.selected.clear();
                self.source = Some(p.clone());
                self.undo.clear();
                self.redo.clear();
                self.saved_depth = 0;
                self.password = pw.clone();
                self.banner_dismissed = false;
                self.force_locked = false;
                self.test_blocked = false;
                if self.shot.is_none() {
                    self.remember(&p);
                }
                self.path = Some(p);
            }
            Err(e) => {
                if e.to_lowercase().contains("password") && pw.is_empty() {
                    self.pending_open = Some(p);
                    self.in1.clear();
                    self.dialog = Dialog::Password(Act::Open);
                } else if e.to_lowercase().contains("password") {
                    self.fail("Wrong password — could not open the archive".into());
                } else {
                    self.fail(format!("Could not open: {e}"));
                }
            }
        }
    }

    fn fail(&mut self, m: String) {
        self.status = m;
        self.error = true;
    }
    fn ok(&mut self, m: String) {
        self.status = m;
        self.error = false;
    }

    fn pick_open(&mut self, dir: Option<PathBuf>) {
        let mut d = rfd::FileDialog::new()
            .add_filter("Archives", &["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz4", "cab", "iso", "jar", "cbz", "cbr", "docx", "xlsx", "pptx", "epub", "apk", "war", "whl", "wim", "arj", "lzh", "lha", "sit", "cpio", "rpm", "deb", "udeb", "a", "ar", "lib", "vhd", "dmg"])
            .add_filter("All files", &["*"]);
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            self.open(p);
        }
    }

    fn goto(&mut self, to: Vec<String>) {
        if to != self.cwd {
            self.back.push(std::mem::replace(&mut self.cwd, to));
            self.fwd.clear();
        }
    }

    fn submit_password(&mut self, act: Act, ctx: &egui::Context) {
        if self.in1.is_empty() {
            self.dialog = Dialog::Password(act);
            self.fail("Enter a password or cancel to provide it later".into());
            return;
        }
        self.password = std::mem::take(&mut self.in1);
        self.dialog = Dialog::None;
        match act {
            Act::Open => {
                if let Some(p) = self.pending_open.take() {
                    self.open_pw(p, self.password.clone());
                }
            }
            Act::Extract(s) => self.extract(s),
            Act::Test => self.test(),
            Act::View => self.view(ctx),
            Act::OpenFile => self.view_file(ctx, true),
            Act::Unlock => {
                self.test_blocked = false;
                self.ok("Password saved for this archive - ready to extract or preview".into());
            }
        }
    }

    fn needs_password(&self) -> bool {
        self.password.is_empty() && (archive::is_encrypted(&self.entries) || self.force_locked)
    }

    /// True when an error says the archive needs a password we do not have yet.
    fn pw_err(&mut self, e: &str) -> bool {
        if self.password.is_empty() && e.to_lowercase().contains("password") {
            self.force_locked = true;
            true
        } else {
            false
        }
    }

    fn extract(&mut self, selected_only: bool) {
        if self.busy() {
            return;
        }
        if self.path.is_none() {
            return;
        }
        if selected_only && self.selected.is_empty() {
            return self.fail("Select one or more items first".into());
        }
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(Act::Extract(selected_only));
            return;
        }
        if self.extract_destination.is_empty() {
            if let Some(dir) = self.destinations.first() {
                self.extract_destination = dir.to_string_lossy().to_string();
            }
        }
        self.dialog = Dialog::Extract(selected_only);
    }

    fn extract_to(&mut self, p: PathBuf, dir: PathBuf, sel: Vec<String>, selected_only: bool) {
        if self.busy() { return; }
        let all = sel.is_empty();
        let Some(total) = self.entries.iter().filter(|e| !e.is_dir && (all || archive::matches(&e.path, &sel)))
            .try_fold(0u64, |total, e| total.checked_add(e.size)) else {
                return self.fail("Extracted size exceeds the supported limit".into());
            };
        let pw = self.pw();
        let entries = self.entries.clone();
        let policy = self.extract_policy;
        let open_folder = self.extract_open;
        let files = self.entries.iter().filter(|e| !e.is_dir && (all || archive::matches(&e.path, &sel))).count();
        self.spawn_job("Extracting", &format!("To {}", dir.display()), total, files, move || {
            JobOut::Extract(extraction::run(&p, &dir, &sel, &pw, &entries, policy), selected_only, open_folder)
        });
    }

    fn test(&mut self) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(Act::Test);
            return;
        }
        let pw = self.pw();
        self.spawn_job("Testing archive", "Verifying file contents", self.entries.iter().map(|e| e.size).sum(), self.entries.iter().filter(|e| !e.is_dir).count(), move || JobOut::Test(archive::test(&p, &pw)));
    }
    fn level(&self) -> u8 {
        [0, 1, 6, 9][self.level_idx.min(3)]
    }

    /// Re-read the archive after it changed, keeping the current folder.
    fn refresh(&mut self) {
        let Some(p) = self.path.clone() else { return };
        match archive::list(&p, &self.password) {
            Ok(mut v) => {
                v.retain(|e| !e.path.is_empty() && e.path != ".");
                self.entries = v;
                self.selected.clear();
                let c = self.cwd.join("/");
                if !self.cwd.is_empty() && !self.entries.iter().any(|e| e.path == c || e.path.starts_with(&format!("{c}/"))) {
                    self.cwd = self.base.clone();
                }
            }
            Err(e) => self.fail(format!("Could not read archive: {e}")),
        }
    }

    fn tmp_dir(&self) -> PathBuf {
        std::env::temp_dir().join(format!("zipper-{}", std::process::id()))
    }

    fn dirty(&self) -> bool {
        self.undo.len() != self.saved_depth
    }

    /// Password to use for reading (only when the archive really is protected).
    fn pw(&self) -> String {
        if archive::is_encrypted(&self.entries) || self.force_locked { self.password.clone() } else { String::new() }
    }

    fn snapshot(&mut self) -> Result<PathBuf, String> {
        let cur = self.path.clone().ok_or("Open an archive first")?;
        self.snap_n += 1;
        let dir = self.tmp_dir().join("snaps");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let s = dir.join(format!("snap{}.bin", self.snap_n));
        std::fs::copy(&cur, &s).map_err(|e| e.to_string())?;
        Ok(s)
    }

    /// Edits happen on a private working copy so Save / Undo / Redo can work.
    fn begin_edit(&mut self) -> Result<(), String> {
        let src = self.source.clone().ok_or("Open an archive first")?;
        if !archive::can_edit(&src) {
            return Err("This format can't be edited — use Save as to convert it first".into());
        }
        if self.path == self.source {
            let dir = self.tmp_dir().join("work");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let w = dir.join(src.file_name().unwrap_or_default());
            std::fs::copy(&src, &w).map_err(|e| e.to_string())?;
            self.path = Some(w);
        }
        let s = self.snapshot()?;
        self.undo.push(s);
        self.redo.clear();
        Ok(())
    }

    fn end_edit(&mut self, ok: bool) {
        if !ok {
            if let Some(s) = self.undo.pop() {
                let _ = std::fs::remove_file(s);
            }
        }
    }

    fn add(&mut self) {
        if self.path.is_none() {
            return self.fail("Open an archive first".into());
        }
        let Some(files) = rfd::FileDialog::new().set_title("Add files").pick_files() else { return };
        self.add_paths(files);
    }

    fn add_paths(&mut self, files: Vec<PathBuf>) {
        let files: Vec<PathBuf> = files.into_iter().filter(|f| f.is_file()).collect();
        if files.is_empty() {
            return self.fail("Only files can be added for now (not folders)".into());
        }
        let prefix = if self.cwd.is_empty() { String::new() } else { format!("{}/", self.cwd.join("/")) };
        let level = self.level();
        let n = files.len();
        let pw = self.pw();
        self.edit(format!("Added {n} file(s) — Save to keep the change"), move |p| archive::add_files(p, &files, &prefix, level, &pw));
    }

    fn handle_drop(&mut self, files: Vec<PathBuf>) {
        let is_archive = |p: &PathBuf| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            [".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst", ".lz4", ".cab", ".iso", ".jar", ".cbz", ".cbr", ".epub", ".apk", ".whl", ".wim", ".arj", ".lzh", ".lha", ".sit", ".cpio", ".rpm", ".deb", ".udeb", ".a", ".ar"].iter().any(|e| n.ends_with(e))
        };
        if self.path.is_none() || (files.len() == 1 && is_archive(&files[0])) {
            self.open(files[0].clone());
        } else {
            self.add_paths(files);
        }
    }

    fn delete(&mut self) {
        let sel: Vec<String> = self.selected.iter().cloned().collect();
        let pw = self.pw();
        let n = sel.len();
        self.edit(format!("Deleted {n} item(s) — Save to keep the change"), move |p| archive::delete_entries(p, &sel, &pw));
    }

    fn encrypt(&mut self, pw: &str) {
        let newpw = pw.to_string();
        let old = self.pw();
        let level = self.level();
        let np = newpw.clone();
        self.edit_with("Archive encrypted — Save to keep the change".into(), Some(newpw), move |p| archive::encrypt_zip(p, &np, level, &old));
    }
    fn undo_redo(&mut self, undo: bool) {
        if self.busy() {
            return;
        }
        let popped = if undo { self.undo.pop() } else { self.redo.pop() };
        let Some(s) = popped else { return };
        let Some(cur) = self.path.clone() else { return };
        let other = match self.snapshot() {
            Ok(o) => o,
            Err(e) => return self.fail(e),
        };
        if let Err(e) = std::fs::copy(&s, &cur) {
            return self.fail(e.to_string());
        }
        let _ = std::fs::remove_file(s);
        if undo { self.redo.push(other) } else { self.undo.push(other) }
        self.refresh();
        self.ok(if undo { "Undone".into() } else { "Redone".into() });
    }

    fn save(&mut self) {
        if self.busy() {
            return;
        }
        let (Some(src), Some(cur)) = (self.source.clone(), self.path.clone()) else { return };
        if !self.dirty() {
            return self.ok("No changes to save".into());
        }
        match std::fs::copy(&cur, &src) {
            Ok(_) => {
                self.saved_depth = self.undo.len();
                self.ok("Saved".into());
            }
            Err(e) => self.fail(format!("Save failed: {e}")),
        }
    }

    fn do_save_as(&mut self) {
        if self.busy() {
            return;
        }
        let Some(cur) = self.path.clone() else { return };
        let fmt = archive::OutFmt::ALL[self.fmt_idx.min(archive::OutFmt::ALL.len() - 1)];
        let name = self.source.as_ref().and_then(|s| s.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or("archive".into());
        let stem = name.split('.').next().unwrap_or("archive").to_string();
        let last = fmt.ext().rsplit('.').next().unwrap_or("zip");
        let Some(mut dest) = rfd::FileDialog::new().set_title("Save as").set_file_name(format!("{stem}.{}", fmt.ext())).add_filter(fmt.label(), &[last]).save_file() else { return };
        if !dest.to_string_lossy().to_lowercase().ends_with(fmt.ext()) {
            dest = PathBuf::from(format!("{}.{}", dest.display(), fmt.ext()));
        }
        let pw = self.pw();
        let label = fmt.label();
        let d2 = dest.clone();
        let fname = dest.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.spawn_job(&format!("Converting to {label}"), &fname, self.entries.iter().map(|e| e.size).sum(), self.entries.iter().filter(|e| !e.is_dir).count(), move || {
            JobOut::Msg(archive::convert(&cur, &pw, &d2, fmt).map(|_| format!("Saved a {label} copy: {}", d2.display())).map_err(|e| format!("Save as failed: {e}")))
        });
    }

    fn split(&mut self, mb: u64) {
        if self.busy() {
            return;
        }
        let Some(p) = self.source.clone() else { return };
        self.spawn_job("Splitting archive", "Writing numbered parts", 0, 0, move || {
            JobOut::Msg(archive::split(&p, mb).map(|n| format!("Split into {n} part(s) next to the original")))
        });
    }
    /// Shows the small pop-up windows (password, split size, delete confirmation, settings…).
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.dialog == Dialog::None {
            return;
        }
        let d = self.dialog;
        if let Dialog::Extract(selected_only) = d {
            let mut open = true;
            let mut start = false;
            egui::Window::new("Extract files").open(&mut open).collapsible(false).resizable(false)
                .default_width(510.0).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.label("Destination folder:");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.extract_destination).desired_width(390.0));
                        if ui.button("Browse...").clicked() {
                            let mut picker = rfd::FileDialog::new().set_title("Extract to...");
                            if !self.extract_destination.is_empty() { picker = picker.set_directory(&self.extract_destination); }
                            if let Some(dir) = picker.pick_folder() { self.extract_destination = dir.to_string_lossy().to_string(); }
                        }
                    });
                    if !self.destinations.is_empty() {
                        egui::ComboBox::from_id_salt("recent_destinations").selected_text("Recent destinations").width(440.0).show_ui(ui, |ui| {
                            for dir in &self.destinations {
                                if ui.selectable_label(false, dir.display().to_string()).clicked() {
                                    self.extract_destination = dir.to_string_lossy().to_string();
                                }
                            }
                        });
                    }
                    ui.add_space(8.0);
                    ui.label("When a filename already exists:");
                    for policy in extraction::Conflict::ALL {
                        ui.radio_value(&mut self.extract_policy, policy, policy.label());
                    }
                    ui.checkbox(&mut self.extract_open, "Open destination folder when finished");
                    ui.add_space(8.0);
                    ui.add(egui::Label::new("Free space is checked before decoding. Files are staged in the destination; incomplete temporary files are removed on cancellation or failure. Completed replacements cannot be undone.").wrap());
                    ui.add(egui::Label::new("Required space uses the sizes reported by the archive. Some formats do not report sizes; unexpected disk-full errors are still reported.").wrap());
                    start = ui.add_enabled(self.job.is_none() && !self.extract_destination.trim().is_empty(), egui::Button::new("Extract")).clicked();
                });
            if !open { self.dialog = Dialog::None; }
            if start {
                if let Some(path) = self.path.clone() {
                    let selected = if selected_only { self.selected.iter().cloned().collect() } else { vec![] };
                    let dest = PathBuf::from(self.extract_destination.trim());
                    self.dialog = Dialog::None;
                    self.extract_to(path, dest, selected, selected_only);
                }
            }
            return;
        }
        if d == Dialog::Help {
            let mut open = true;
            egui::Window::new("Help").open(&mut open).default_width(730.0).resizable(true)
                .collapsible(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    egui::ScrollArea::both().max_height(480.0).show(ui, |ui| {
                        ui.label("Open an archive, select files or folders, then Extract. Drag and drop works too.");
                        ui.label("Extraction offers Skip (default), Replace or Rename for conflicts, recent destinations, and Open folder when finished. Open destination is also available after success.");
                        ui.label("Free space is checked against reported sizes before decoding. Files are staged in the destination so incomplete files can be removed on errors or cancellation; completed replacements cannot be undone.");
                        ui.label("Double-click extracts only the chosen file and opens its default app. View previews text and images.");
                        ui.add_space(10.0);
                        ui.heading("Supported formats");
                        ui.label("Read includes browsing and extraction. Edit means add, delete, rename and create folders.");
                        ui.add_space(6.0);
                        egui::Grid::new("format_support").striped(true).spacing([16.0, 8.0]).show(ui, |ui| {
                            for title in ["Format", "Read", "Edit", "Notes"] {
                                ui.strong(title);
                            }
                            ui.end_row();
                            for (format, editable, note) in [
                                ("ZIP / ZIP-based files", true, "Includes DOCX, XLSX, EPUB, APK and JAR; edit as an archive, not as a document."),
                                ("RAR", true, "Reads all versions; writes RAR5. Multipart RAR is read-only."),
                                ("7z", true, "Built in; some unsupported methods need installed 7-Zip."),
                                ("TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST, TAR.LZ4", true, "Read and edit; Save as can create these formats."),
                                ("GZ, BZ2, XZ, ZST, LZ4", false, "Single compressed files; extract or convert with Save as."),
                                ("ISO", false, "ISO9660, Joliet, Rock Ridge and UDF; no mounting required."),
                                ("CAB, CPIO, AR / DEB", false, "Built-in read-only support."),
                                ("LHA / LZH, StuffIt", false, "Built-in read-only support."),
                                ("WIM, DMG, VHD and others", false, "Read requires installed 7-Zip and a format it supports."),
                            ] {
                                ui.add_sized(vec2(215.0, 0.0), egui::Label::new(format).wrap());
                                let mut read = true;
                                ui.add_enabled(false, egui::Checkbox::without_text(&mut read));
                                let mut edit = editable;
                                ui.add_enabled(false, egui::Checkbox::without_text(&mut edit));
                                ui.add_sized(vec2(330.0, 0.0), egui::Label::new(note).wrap());
                                ui.end_row();
                            }
                        });
                        ui.add_space(10.0);
                        ui.label("Encryption creation: ZIP and RAR only. Passwords are requested when needed; Test runs only when chosen.");
                        ui.label("Save as: ZIP, RAR, 7z and TAR variants. Editing ZIP-based documents can invalidate their application-specific structure or signatures.");
                        ui.label("Shortcuts: Ctrl+S Save | Ctrl+Shift+S Save as | Ctrl+Z Undo | Ctrl+Y Redo | F2 Rename | Del Delete");
                    });
                });
            if !open { self.dialog = Dialog::None; }
            return;
        }
        if d == Dialog::ConfirmClose {
            let mut act = 0;
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label("This archive has changes that haven't been saved.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Save and close").clicked() {
                        act = 1;
                    }
                    if ui.button("Discard changes").clicked() {
                        act = 2;
                    }
                    if ui.button("Cancel").clicked() {
                        act = 3;
                    }
                });
            });
            match act {
                1 => {
                    self.save();
                    if !self.dirty() {
                        self.quit_now(ctx);
                    } else {
                        self.dialog = Dialog::None;
                    }
                }
                2 => self.quit_now(ctx),
                3 => self.dialog = Dialog::None,
                _ => {}
            }
            return;
        }
        let title = match d {
            Dialog::Password(_) => "Password required",
            Dialog::SetPassword => "Encrypt archive",
            Dialog::Split => "Split archive",
            Dialog::ConfirmDelete => "Delete selected items?",
            Dialog::Settings => "Settings",
            Dialog::SaveAs => "Save as",
            Dialog::Rename => "Rename",
            Dialog::NewFolder => "New folder",
            Dialog::Extract(_) | Dialog::Help | Dialog::ConfirmClose | Dialog::None => "",
        };
        let (mut go, mut cancel, mut theme) = (false, false, false);
        egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            match d {
                Dialog::Password(_) => {
                    ui.label("This archive is protected. Enter its password:");
                    ui.add(egui::TextEdit::singleline(&mut self.in1).password(true));
                }
                Dialog::SetPassword => {
                    ui.label("Choose a password. Keep it safe — it can't be recovered.");
                    ui.add(egui::TextEdit::singleline(&mut self.in1).password(true).hint_text("Password"));
                    ui.add(egui::TextEdit::singleline(&mut self.in2).password(true).hint_text("Repeat password"));
                }
                Dialog::Split => {
                    ui.label("Size of each part, in MB:");
                    ui.add(egui::TextEdit::singleline(&mut self.in1));
                }
                Dialog::ConfirmDelete => {
                    ui.label(format!("{} item(s) will be removed from the archive.", self.selected.len()));
                }
                Dialog::Rename | Dialog::NewFolder => {
                    ui.label(if d == Dialog::Rename { "New name:" } else { "Folder name:" });
                    ui.add(egui::TextEdit::singleline(&mut self.in1));
                }
                Dialog::SaveAs => {
                    ui.label("Save a copy converted to:");
                    for (i, f) in archive::OutFmt::ALL.iter().enumerate() {
                        ui.radio_value(&mut self.fmt_idx, i, f.label());
                    }
                }
                Dialog::Settings => {
                    let mut dark = dk();
                    if ui.checkbox(&mut dark, "Dark mode").changed() {
                        theme = true;
                    }
                    ui.add_space(6.0);
                    ui.label("Compression level used by Add and Encrypt:");
                    egui::ComboBox::from_id_salt("comp").selected_text(["Store", "Fast", "Normal", "Maximum"][self.level_idx]).show_ui(ui, |ui| {
                        for (i, l) in ["Store", "Fast", "Normal", "Maximum"].iter().enumerate() {
                            ui.selectable_value(&mut self.level_idx, i, *l);
                        }
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("Zipper-R {} · free & open source", env!("CARGO_PKG_VERSION"))).color(muted()));
                }
                Dialog::Extract(_) | Dialog::Help | Dialog::ConfirmClose | Dialog::None => {}
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if theme {
            self.toggle_dark(ctx);
        }
        if cancel {
            self.dialog = Dialog::None;
        }
        if go {
            self.dialog = Dialog::None;
            match d {
                Dialog::Password(act) => self.submit_password(act, ctx),
                Dialog::SetPassword => {
                    if self.in1.is_empty() || self.in1 != self.in2 {
                        self.fail("Passwords are empty or don't match".into());
                    } else {
                        let pw = self.in1.clone();
                        self.encrypt(&pw);
                    }
                }
                Dialog::Split => match self.in1.trim().parse::<u64>() {
                    Ok(mb) if mb > 0 => self.split(mb),
                    _ => self.fail("Enter a size in MB, for example 10".into()),
                },
                Dialog::ConfirmDelete => self.delete(),
                Dialog::SaveAs => self.do_save_as(),
                Dialog::Rename => self.do_rename(),
                Dialog::NewFolder => self.do_new_folder(),
                Dialog::Settings | Dialog::Extract(_) | Dialog::Help | Dialog::ConfirmClose | Dialog::None => {}
            }
        }
    }

    fn rows(&self) -> Vec<Row> {
        let q = self.filter.to_lowercase();
        let prefix = if self.cwd.is_empty() { String::new() } else { format!("{}/", self.cwd.join("/")) };
        let mut dirs: BTreeSet<String> = BTreeSet::new();
        let mut files: Vec<Row> = vec![];
        let mut dir_meta: std::collections::HashMap<String, String> = Default::default();
        for e in &self.entries {
            let mk = |name: String| Row { name, full: e.path.clone(), is_dir: e.is_dir, size: e.size, packed: e.packed, modified: e.modified.clone(), crc: e.crc, enc: e.encrypted };
            if !q.is_empty() {
                if e.path.to_lowercase().contains(&q) {
                    let name = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
                    if e.is_dir {
                        dirs.insert(e.path.clone());
                        dir_meta.insert(e.path.clone(), e.modified.clone());
                    } else {
                        files.push(mk(name));
                    }
                }
                continue;
            }
            let Some(rest) = e.path.strip_prefix(&prefix) else { continue };
            if rest.is_empty() {
                continue;
            }
            if let Some((d, _)) = rest.split_once('/') {
                dirs.insert(format!("{prefix}{d}"));
            } else if e.is_dir {
                dirs.insert(e.path.clone());
                dir_meta.insert(e.path.clone(), e.modified.clone());
            } else {
                files.push(mk(rest.to_string()));
            }
        }
        let mut out: Vec<Row> = dirs
            .into_iter()
            .map(|d| Row {
                name: d.rsplit('/').next().unwrap_or(&d).to_string(),
                modified: dir_meta.get(&d).cloned().unwrap_or_default(),
                full: d,
                is_dir: true,
                size: 0,
                packed: None,
                crc: None,
                enc: false,
            })
            .collect();
        out.sort_by_key(|r| r.name.to_lowercase());
        if self.sort_col == 0 && !self.sort_asc {
            out.reverse();
        }
        let ratio = |r: &Row| match r.packed {
            Some(p) if r.size > 0 => ((1.0 - p as f64 / r.size as f64) * 1000.0) as i64,
            _ => -1,
        };
        files.sort_by(|a, b| {
            let o = match self.sort_col {
                1 => a.size.cmp(&b.size),
                2 => a.packed.cmp(&b.packed),
                3 => ratio(a).cmp(&ratio(b)),
                4 => type_of(&a.name, false).cmp(&type_of(&b.name, false)),
                5 => a.modified.cmp(&b.modified),
                _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            if self.sort_asc { o } else { o.reverse() }
        });
        out.extend(files);
        out
    }

    fn folders(&self) -> Vec<String> {
        let mut s = BTreeSet::new();
        for e in &self.entries {
            let parts: Vec<&str> = e.path.split('/').collect();
            let n = if e.is_dir { parts.len() } else { parts.len() - 1 };
            for i in 1..=n {
                s.insert(parts[..i].join("/"));
            }
        }
        s.into_iter().collect()
    }
}


fn tool(ui: &mut egui::Ui, icon: Icon, color: Color32, label: &str, enabled: bool) -> bool {
    let width = ((ui.ctx().content_rect().width() - 150.0) / 15.0).clamp(64.0, 74.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 66.0), Sense::click());
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, soft());
    }
    let c = if enabled { color } else { dis() };
    icons::draw(ui.painter(), icon, pos2(rect.center().x, rect.top() + 22.0), 25.0, c);
    ui.painter().text(
        pos2(rect.center().x, rect.top() + 52.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        if enabled { ink() } else { dis() },
    );
    enabled && resp.clicked()
}

fn btn(ui: &mut egui::Ui, w: f32, text: &str, icon: Option<Icon>, fill: Color32, fg: Color32, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
    let f = if enabled { fill } else { fill.gamma_multiply(0.5) };
    ui.painter().rect_filled(rect, 8.0, f);
    if fill == bg() {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
    }
    let fg = if enabled { fg } else { fg.gamma_multiply(0.55) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(14.5), fg);
    let iw = if icon.is_some() { 24.0 } else { 0.0 };
    let x0 = rect.center().x - (galley.size().x + iw) / 2.0;
    if let Some(i) = icon {
        icons::draw(ui.painter(), i, pos2(x0 + 8.0, rect.center().y), 15.0, fg);
    }
    ui.painter().galley(pos2(x0 + iw, rect.center().y - galley.size().y / 2.0), galley, fg);
    enabled && resp.clicked()
}

fn nav_button(ui: &mut egui::Ui, icon: Icon, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
    ui.painter().rect_filled(rect, 7.0, bg());
    ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
    icons::draw(ui.painter(), icon, rect.center(), 17.0, if enabled { ink() } else { dis() });
    enabled && resp.clicked()
}

fn badge(p: &egui::Painter, c: egui::Pos2, name: &str, selected: bool, big: bool) {
    let ext = name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
    let (label, bg, fg): (String, Color32, Color32) = match ext.as_str() {
        "py" => ("PY".into(), Color32::from_rgb(254, 243, 199), Color32::from_rgb(180, 83, 9)),
        "cmd" | "bat" | "sh" | "ps1" => ("CMD".into(), ln(), soft_fg()),
        "exe" | "msi" | "dll" => ("EXE".into(), hilite(), BLUE),
        "" => ("—".into(), soft(), muted()),
        e => (e.chars().take(3).collect::<String>().to_uppercase(), soft(), soft_fg()),
    };
    let (bg, fg) = if selected && label == "EXE" || big { (BLUE, Color32::WHITE) } else { (bg, fg) };
    let size = if big { vec2(40.0, 40.0) } else { vec2(30.0, 19.0) };
    p.rect_filled(Rect::from_center_size(c, size), if big { 8.0 } else { 4.0 }, bg);
    p.text(c, Align2::CENTER_CENTER, label, FontId::proportional(if big { 11.0 } else { 9.5 }), fg);
}

fn caret(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    let pts = if open {
        vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
    } else {
        vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
    };
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Folder-tree row. Returns (row clicked, caret clicked).
fn tree_item(ui: &mut egui::Ui, depth: usize, expandable: bool, open: bool, text: &str, active: bool) -> (bool, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if active {
        ui.painter().rect_filled(rect, 8.0, hilite());
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, soft());
    }
    let col = if active { onhi() } else { ink() };
    let x0 = rect.left() + 10.0 + depth as f32 * 16.0;
    let cy = rect.center().y;
    let caret_rect = Rect::from_center_size(pos2(x0 + 4.0, cy), vec2(18.0, 24.0));
    if expandable {
        caret(ui.painter(), pos2(x0 + 4.0, cy), open, if active { BLUE } else { muted() });
    }
    icons::draw(ui.painter(), Icon::Folder, pos2(x0 + 26.0, cy), 15.0, if active { BLUE } else { muted() });
    ui.painter().text(pos2(x0 + 42.0, cy), Align2::LEFT_CENTER, text, FontId::proportional(13.5), col);
    let caret_hit = expandable && resp.clicked() && ui.input(|i| i.pointer.interact_pos()).map(|p| caret_rect.contains(p)).unwrap_or(false);
    (resp.clicked() && !caret_hit, caret_hit)
}

fn side_item(ui: &mut egui::Ui, icon: Icon, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, soft());
    }
    icons::draw(ui.painter(), icon, pos2(rect.left() + 18.0, rect.center().y), 15.0, muted());
    ui.painter().text(pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, text, FontId::proportional(13.5), ink());
    resp.clicked()
}

const PURPLE: Color32 = Color32::from_rgb(109, 40, 217);

const RED: Color32 = Color32::from_rgb(200, 40, 40);

fn undo_redo_pair(ui: &mut egui::Ui, can_undo: bool, can_redo: bool) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(46.0, 66.0), Sense::hover());
    let mut out = (false, false);
    for (i, (icon, en)) in [(Icon::Undo, can_undo), (Icon::Redo, can_redo)].into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top() + 3.0 + i as f32 * 31.0), vec2(34.0, 29.0));
        let resp = ui.interact(r, ui.id().with(("ur", i)), Sense::click());
        ui.painter().rect_filled(r, 6.0, bg());
        ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
        icons::draw(ui.painter(), icon, r.center(), 13.0, if en { ink() } else { dis() });
        if en && resp.clicked() {
            if i == 0 { out.0 = true } else { out.1 = true }
        }
    }
    out
}

fn recent_item(ui: &mut egui::Ui, label: &str, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, soft());
    }
    let b = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(26.0, 16.0));
    ui.painter().rect_filled(b, 4.0, hilite());
    ui.painter().text(b.center(), Align2::CENTER_CENTER, label, FontId::proportional(9.0), BLUE);
    let clip = Rect::from_min_max(rect.min, pos2(rect.right() - 6.0, rect.max.y));
    let shown: String = if text.chars().count() > 17 { format!("{}…", text.chars().take(16).collect::<String>()) } else { text.to_string() };
    ui.painter().with_clip_rect(clip).text(pos2(rect.left() + 48.0, rect.center().y), Align2::LEFT_CENTER, shown, FontId::proportional(13.5), ink());
    resp.clicked()
}

fn kv(ui: &mut egui::Ui, k: &str, v: String, c: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).size(12.5).color(muted()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(v).size(12.5).color(c)));
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.handle_drop(dropped);
        }

        self.frames += 1;
        ctx.request_repaint();
        if let Some(file) = self.shot.clone() {
            if self.frames == 120 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                    let (w, h) = (img.width() as u32, img.height() as u32);
                    let raw: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                    if let Some(parent) = std::path::Path::new(&file).parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = image::save_buffer(&file, &raw, w, h, image::ColorType::Rgba8);
                    std::process::exit(0);
                })));
            }
        }

        if self.frames == 5 && std::env::args().any(|a| a == "--demo-extract") {
            if let (Some(p), Some(i)) = (self.path.clone(), std::env::args().position(|a| a == "--demo-extract")) {
                if let Some(d) = std::env::args().nth(i + 1) {
                    self.extract_to(p, PathBuf::from(d), vec![], false);
                }
            }
        }
        if self.frames == 5 && std::env::args().any(|a| a == "--preview-first") {
            let target = self.entries.iter().find(|e| !e.is_dir && e.path.ends_with(".txt")).map(|e| e.path.clone());
            if let Some(t) = target {
                self.selected.insert(t);
                self.view(&ctx);
            }
        }
        let has = self.path.is_some();
        let fname = self.path.as_ref().map(|p| p.file_name().unwrap_or_default().to_string_lossy().to_string());
        let parent_name = self
            .source
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let rows = self.rows();
        let sel_rows: Vec<&Row> = rows.iter().filter(|r| self.selected.contains(&r.full)).collect();
        let sel_size: u64 = sel_rows.iter().map(|r| r.size).sum();
        let sel_count = sel_rows.len();
        let single: Option<Row> = if sel_count == 1 {
            let r = sel_rows[0];
            Some(Row { name: r.name.clone(), full: r.full.clone(), is_dir: r.is_dir, size: r.size, packed: r.packed, modified: r.modified.clone(), crc: r.crc, enc: r.enc })
        } else {
            None
        };
        let row_count = rows.len();
        let dirty = self.dirty();
        let busy_line = self.job_line();
        let enc_any = archive::is_encrypted(&self.entries) || self.force_locked;
        let (k_z, k_y, k_s, k_shift) = ctx.input(|i| {
            let c = i.modifiers.command;
            (c && i.key_pressed(egui::Key::Z), c && i.key_pressed(egui::Key::Y), c && i.key_pressed(egui::Key::S), i.modifiers.shift)
        });
        if k_z && !k_shift {
            self.undo_redo(true);
        } else if k_y || (k_z && k_shift) {
            self.undo_redo(false);
        } else if k_s && k_shift && has {
            self.dialog = Dialog::SaveAs;
        } else if k_s {
            self.save();
        }

        let mut flip_theme = false;
        // ---- dark header
        egui::Panel::top("hdr")
            .frame(egui::Frame::new().fill(HDR).inner_margin(egui::Margin::symmetric(14, 9)))
            .show_inside(ui, |ui| {
                let bar = ui.available_rect_before_wrap();
                let drag = ui.interact(Rect::from_min_size(bar.min, vec2(bar.width() - 150.0, 28.0)), ui.id().with("drag"), Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
                }
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    ui.painter().rect_filled(r, 6.0, BLUE);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "Z", FontId::proportional(15.0), Color32::WHITE);
                    ui.label(RichText::new("Zipper-R").strong().size(15.0).color(Color32::WHITE));
                    if enc_any {
                        egui::Frame::new().fill(Color32::from_rgb(59, 35, 110)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                icons::draw(ui.painter(), Icon::Lock, r.center(), 11.0, Color32::from_rgb(196, 181, 253));
                                ui.label(RichText::new("Encrypted").size(11.5).color(Color32::from_rgb(196, 181, 253)));
                            });
                        });
                    }
                    if dirty {
                        ui.label(RichText::new("● Unsaved changes").size(12.0).color(AMBER));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let g = Color32::from_gray(200);
                        for kind in 0..3 {
                            let (r, resp) = ui.allocate_exact_size(vec2(36.0, 26.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(r, 6.0, if kind == 0 { Color32::from_rgb(220, 38, 38) } else { Color32::from_rgb(55, 65, 81) });
                            }
                            let c = r.center();
                            let st = Stroke::new(1.4, g);
                            let p = ui.painter();
                            match kind {
                                0 => {
                                    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                                    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
                                }
                                1 => {
                                    p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1.0, st, StrokeKind::Inside);
                                }
                                _ => {
                                    p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
                                }
                            }
                            if resp.clicked() {
                                match kind {
                                    0 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                    1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)),
                                    _ => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                                }
                            }
                        }
                        ui.add_space(6.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 26.0), Sense::click());
                        let resp = resp.on_hover_text(if dk() { "Switch to light mode" } else { "Switch to dark mode" });
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 6.0, Color32::from_rgb(55, 65, 81));
                        }
                        let c = r.center();
                        let g = Color32::from_gray(200);
                        if dk() {
                            ui.painter().circle_stroke(c, 4.0, Stroke::new(1.4, g));
                            for i in 0..8 {
                                let (s, co) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                                ui.painter().line_segment([c + vec2(co * 6.5, s * 6.5), c + vec2(co * 9.0, s * 9.0)], Stroke::new(1.4, g));
                            }
                        } else {
                            ui.painter().circle_filled(c, 7.0, g);
                            ui.painter().circle_filled(c + vec2(3.5, -3.0), 6.0, HDR);
                        }
                        if resp.clicked() {
                            flip_theme = true;
                        }
                    });
                });
            });

        self.dialogs(&ctx);
        if flip_theme {
            self.toggle_dark(&ctx);
        }
        self.poll_job(&ctx);
        Self::progress_window(&mut self.job, &ctx);

        // ---- close warning
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Some(j) = &mut self.job {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                j.background = false;
                self.fail("An operation is running. Cancel it or minimize the window to keep it working.".into());
            } else if self.dirty() && !self.quit {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Dialog::ConfirmClose;
            } else {
                let _ = std::fs::remove_dir_all(self.tmp_dir());
            }
        }

        // ---- preview window
        if self.preview.is_some() {
            let mut open = true;
            if let Some((title, body)) = &self.preview {
                let mid = ctx.content_rect().center();
                egui::Window::new(format!("Preview — {title}")).open(&mut open).default_pos(mid - vec2(360.0, 260.0)).default_size([720.0, 480.0]).min_size([320.0, 200.0]).resizable(true).show(&ctx, |ui| match body {
                    Body::Text(t) => {
                        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(t).monospace().size(12.5)).extend());
                        });
                    }
                    Body::Image(tex, w, h) => {
                        let s = (600.0 / w).min(400.0 / h).min(1.0);
                        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                            ui.image((tex.id(), vec2(w * s, h * s)));
                        });
                    }
                    Body::Msg(m) => {
                        ui.label(m);
                    }
                });
            }
            if !open {
                self.preview = None;
            }
        }

        // ---- keyboard shortcuts for editing
        if !ctx.egui_wants_keyboard_input() && self.dialog == Dialog::None && has {
            if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                self.open_rename();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selected.is_empty() {
                self.dialog = Dialog::ConfirmDelete;
            }
        }

        // ---- bottom bar
        egui::Panel::bottom("bottom")
            .frame(egui::Frame::new().fill(bg()).stroke(Stroke::new(1.0, ln())).inner_margin(egui::Margin::symmetric(16, 11)))
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    let busy_now = busy_line.is_some();
                    if let Some((text, frac, known)) = &busy_line {
                        ui.spinner();
                        ui.label(RichText::new(text).strong().color(ink()));
                        if let Some(j) = &mut self.job {
                            if ui.small_button("Show progress").clicked() { j.background = false; }
                            if ui.add_enabled(!j.progress.cancel.is_cancelled(), egui::Button::new("Cancel").small()).clicked() { j.progress.cancel.cancel(); }
                        }
                        ui.add_space(8.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(120.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(rect, 4.0, soft());
                        if *known {
                            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2((rect.width() * frac).max(6.0), rect.height())), 4.0, BLUE);
                        } else {
                            let t = ui.input(|i| i.time) as f32;
                            let w = rect.width() * 0.3;
                            let x = rect.left() + ((t * 0.7) % 1.0) * (rect.width() - w);
                            ui.painter().rect_filled(Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height())), 4.0, BLUE);
                        }
                    }
                    if !busy_now {
                    if sel_count > 0 {
                        ui.label(RichText::new(format!("{sel_count} of {row_count} items")).strong().color(ink()));
                        ui.label(RichText::new(format!("in this folder · {} selected", human(sel_size))).color(muted()));
                    } else {
                        ui.label(RichText::new(format!("{row_count} items")).strong().color(ink()));
                        ui.label(RichText::new("in this folder · none selected").color(muted()));
                    }
                    ui.add_space(10.0);
                    if !self.status.is_empty() {
                        let col = if self.error { RED } else { Color32::from_rgb(22, 163, 74) };
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.0, col);
                        let reserved = if self.last_destination.is_some() { 370.0 } else { 215.0 };
                        ui.add_sized(vec2((ui.available_width() - reserved).max(0.0), 20.0),
                            egui::Label::new(RichText::new(&self.status).color(col)).truncate()).on_hover_text(&self.status);
                    } else if let Some(n) = &fname {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                        icons::draw(ui.painter(), Icon::Download, r.center(), 12.0, muted());
                        let loc = parent_name.clone().unwrap_or_default();
                        ui.label(RichText::new(format!("{loc} › {n}")).size(12.0).color(muted()));
                    }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn(ui, 200.0, "Extract selected", Some(Icon::Download), BLUE, Color32::WHITE, has && sel_count > 0) {
                            self.extract(true);
                        }
                        if !busy_now {
                            if let Some(dir) = self.last_destination.clone() {
                                if ui.button("Open destination").clicked() {
                                    if let Err(e) = launch_folder(&dir) { self.fail(format!("Could not open destination: {e}")); }
                                }
                            }
                        }
                    });
                });
            });

        // ---- toolbar
        egui::Panel::top("tools")
            .frame(egui::Frame::new().fill(bg()).inner_margin(egui::Margin::symmetric(12, 6)))
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let has_sel = has && sel_count > 0;
                    let sep = |ui: &mut egui::Ui| {
                        ui.add_space(6.0);
                        let (r, _) = ui.allocate_exact_size(vec2(1.0, 40.0), Sense::hover());
                        ui.painter().rect_filled(r, 0.0, ln());
                        ui.add_space(6.0);
                    };
                    if tool(ui, Icon::Folder, BLUE, "Open", self.job.is_none()) {
                        self.pick_open(None);
                    }
                    if tool(ui, Icon::Add, Color32::from_rgb(79, 70, 229), "Add", has) {
                        self.add();
                    }
                    if tool(ui, Icon::Extract, BLUE, "Extract", has) {
                        self.extract(!self.selected.is_empty());
                    }
                    if tool(ui, Icon::ExtractTo, BLUE, "Extract to…", has) {
                        self.extract(!self.selected.is_empty());
                    }
                    if tool(ui, Icon::Test, Color32::from_rgb(22, 163, 74), "Test", has) {
                        self.test();
                    }
                    if tool(ui, Icon::View, ink(), "View", has_sel) {
                        self.view(&ctx);
                    }
                    if tool(ui, Icon::Delete, Color32::from_rgb(220, 38, 38), "Delete", has_sel) {
                        self.dialog = Dialog::ConfirmDelete;
                    }
                    sep(ui);
                    if tool(ui, Icon::NewFolder, Color32::from_rgb(234, 88, 12), "New folder", has) {
                        self.in1.clear();
                        self.dialog = Dialog::NewFolder;
                    }
                    if tool(ui, Icon::Lock, PURPLE, "Encrypt", has) {
                        self.in1.clear();
                        self.in2.clear();
                        self.dialog = Dialog::SetPassword;
                    }
                    if tool(ui, Icon::Split, ink(), "Split", has) {
                        self.in1 = "10".into();
                        self.dialog = Dialog::Split;
                    }
                    sep(ui);
                    if tool(ui, Icon::Save, if dirty { BLUE } else { ink() }, "Save", has && dirty) {
                        self.save();
                    }
                    if tool(ui, Icon::SaveAs, ink(), "Save as…", has) {
                        self.dialog = Dialog::SaveAs;
                    }
                    let (u, r) = undo_redo_pair(ui, !self.undo.is_empty(), !self.redo.is_empty());
                    if u {
                        self.undo_redo(true);
                    }
                    if r {
                        self.undo_redo(false);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if tool(ui, Icon::Help, ink(), "Help", true) {
                            self.dialog = Dialog::Help;
                        }
                        if tool(ui, Icon::Gear, ink(), "Settings", true) {
                            self.dialog = Dialog::Settings;
                        }
                    });
                });
            });

        // ---- nav row
        egui::Panel::top("nav")
            .frame(egui::Frame::new().fill(bg()).stroke(Stroke::new(1.0, ln())).inner_margin(egui::Margin::symmetric(14, 10)))
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if nav_button(ui, Icon::Back, !self.back.is_empty()) {
                        if let Some(p) = self.back.pop() {
                            self.fwd.push(std::mem::replace(&mut self.cwd, p));
                        }
                    }
                    if nav_button(ui, Icon::Forward, !self.fwd.is_empty()) {
                        if let Some(p) = self.fwd.pop() {
                            self.back.push(std::mem::replace(&mut self.cwd, p));
                        }
                    }
                    if nav_button(ui, Icon::Up, self.cwd.len() > self.base.len()) {
                        let mut t = self.cwd.clone();
                        t.pop();
                        self.goto(t);
                    }
                    let search_w = 290.0;
                    let crumb_w = (ui.available_width() - search_w - 10.0).max(100.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(crumb_w, 38.0), Sense::hover());
                    ui.painter().rect_filled(rect, 7.0, bg());
                    ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    let mut jump: Option<usize> = None;
                    let root = fname.clone().unwrap_or_else(|| "No archive open".into());
                    c.set_clip_rect(rect.shrink(1.0));
                    egui::ScrollArea::horizontal().id_salt("archive_breadcrumb")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .auto_shrink([false, false]).show(&mut c, |c| {
                            c.horizontal(|c| {
                                c.set_height(38.0);
                                let (dr, _) = c.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                icons::draw(c.painter(), Icon::Doc, dr.center(), 14.0, muted());
                                if c.add(egui::Label::new(RichText::new(&root).size(13.0).color(ink())).extend().sense(Sense::click())).on_hover_text(&root).clicked() {
                                    jump = Some(0);
                                }
                                for (i, part) in self.cwd.iter().enumerate() {
                                    let (cr, _) = c.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                                    icons::draw(c.painter(), Icon::Chevron, cr.center(), 12.0, muted());
                                    if c.add(egui::Label::new(RichText::new(part).size(13.0).color(ink())).extend().sense(Sense::click())).clicked() {
                                        jump = Some(i + 1);
                                    }
                                }
                            });
                        });
                    if let Some(n) = jump {
                        let t = self.cwd[..n].to_vec();
                        self.goto(t);
                    }
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Search in archive")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin { left: 34, right: 8, top: 7, bottom: 7 }),
                    );
                    icons::draw(ui.painter(), Icon::Search, pos2(te.rect.left() + 18.0, te.rect.center().y), 14.0, muted());
                });
            });

        // ---- password banner
        if has && enc_any && self.password.is_empty() && !self.banner_dismissed {
            egui::Panel::top("banner")
                .frame(egui::Frame::new().fill(lav()).inner_margin(egui::Margin::symmetric(16, 10)))
                .show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                        ui.painter().rect_filled(r, 7.0, lav_i());
                        icons::draw(ui.painter(), Icon::Lock, r.center(), 14.0, PURPLE);
                        ui.add_space(6.0);
                        ui.label(RichText::new("This archive is password-protected.").strong().color(purple_d()));
                        let rest = "You will be asked when you extract or preview files.";
                        ui.label(RichText::new(rest).color(purple_d()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (xr, xresp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                            let c = xr.center();
                            let st = Stroke::new(1.4, PURPLE);
                            ui.painter().line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], st);
                            ui.painter().line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], st);
                            if xresp.clicked() {
                                self.banner_dismissed = true;
                            }
                            if btn(ui, 128.0, "Enter password", None, PURPLE, Color32::WHITE, true) {
                                self.in1.clear();
                                self.dialog = Dialog::Password(Act::Unlock);
                            }
                        });
                    });
                });
        }

        // ---- left sidebar
        egui::Panel::left("side")
            .default_size(180.0)
            .min_size(140.0)
            .max_size(360.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(side()).stroke(Stroke::NONE).inner_margin(egui::Margin::symmetric(10, 14)))
            .show_inside(ui, |ui| {
                let recent: Vec<PathBuf> = self.recent.iter().filter(|p| Some(*p) != self.source.as_ref()).take(4).cloned().collect();
                let mut open_recent: Option<PathBuf> = None;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.label(RichText::new("LOCATIONS").size(11.0).strong().color(muted()));
                ui.add_space(6.0);
                for (icon, name) in [(Icon::Monitor, "Desktop"), (Icon::Doc, "Documents"), (Icon::Download, "Downloads")] {
                    if side_item(ui, icon, name) {
                        self.pick_open(home(name));
                    }
                }
                if !recent.is_empty() {
                    ui.add_space(16.0);
                    ui.label(RichText::new("RECENT").size(11.0).strong().color(muted()));
                    ui.add_space(6.0);
                    for r in &recent {
                        let n = r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let ext = n.rsplit_once('.').map(|x| x.1.to_uppercase()).unwrap_or_default();
                        let badge_txt: String = ext.chars().take(3).collect();
                        if recent_item(ui, &badge_txt, &n) {
                            open_recent = Some(r.clone());
                        }
                    }
                }
                ui.add_space(16.0);
                ui.label(RichText::new("ARCHIVE").size(11.0).strong().color(muted()));
                ui.add_space(6.0);
                if let Some(n) = &fname {
                    let folders = self.folders();
                    let base = self.base.join("/");
                    let root_label = self.base.last().cloned().unwrap_or_else(|| n.split('.').next().unwrap_or(n).to_string());
                    let (r, _) = tree_item(ui, 0, true, true, &root_label, self.cwd == self.base);
                    if r {
                        self.goto(self.base.clone());
                    }
                    let has_children = |f: &str| folders.iter().any(|o| o.starts_with(&format!("{f}/")));
                    for f in &folders {
                        let rel = if base.is_empty() { Some(f.as_str()) } else { f.strip_prefix(&format!("{base}/")) };
                        let Some(rel) = rel else { continue };
                        let depth = rel.matches('/').count() + 1;
                        // every ancestor below the root must be expanded
                        let mut visible = true;
                        let mut acc = if base.is_empty() { String::new() } else { format!("{base}/") };
                        let parts: Vec<&str> = rel.split('/').collect();
                        for part in &parts[..parts.len() - 1] {
                            acc.push_str(part);
                            if !self.expanded.contains(&acc) {
                                visible = false;
                            }
                            acc.push('/');
                        }
                        if !visible {
                            continue;
                        }
                        let leaf = parts[parts.len() - 1];
                        let exp = has_children(f);
                        let open = self.expanded.contains(f);
                        let (row, car) = tree_item(ui, depth, exp, open, leaf, self.cwd.join("/") == *f);
                        if car {
                            if !self.expanded.remove(f) {
                                self.expanded.insert(f.clone());
                            }
                        } else if row {
                            self.goto(f.split('/').map(String::from).collect());
                        }
                    }
                } else {
                    ui.label(RichText::new("Nothing open").color(muted()));
                }
                });
                if let Some(p) = open_recent {
                    self.open(p);
                }
            });

        // ---- right details
        let archive_bytes = self.source.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len());
        let folder_dirs = rows.iter().filter(|r| r.is_dir).count();
        let folder_files = rows.iter().filter(|r| !r.is_dir).count();
        let folder_size: u64 = rows.iter().filter(|r| !r.is_dir).map(|r| r.size).sum();
        egui::Panel::right("details")
            .default_size(246.0)
            .min_size(200.0)
            .max_size(460.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(bg()).stroke(Stroke::new(1.0, ln())).inner_margin(egui::Margin::symmetric(16, 16)))
            .show_inside(ui, |ui| {
                let room = (ui.available_height() - 112.0).max(120.0);
                egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new("ARCHIVE").size(11.0).strong().color(muted()));
                ui.add_space(8.0);
                let files = self.entries.iter().filter(|e| !e.is_dir).count();
                let folders = self.folders().len();
                let packed: Option<u64> = if has && self.entries.iter().all(|e| e.packed.is_some() || e.is_dir) { Some(self.entries.iter().map(|e| e.packed.unwrap_or(0)).sum()) } else { None };
                let orig: u64 = self.entries.iter().map(|e| e.size).sum();
                let locked = enc_any && self.password.is_empty();
                let fmt = self.path.as_ref().map(|p| archive::kind(p).label(p)).unwrap_or("—".into());
                kv(ui, "Format", fmt, ink());
                kv(ui, "Contents", if has { format!("{files} files, {folders} folders") } else { "—".into() }, ink());
                kv(ui, "Archive size", archive_bytes.filter(|_| has).map(human).unwrap_or("—".into()), ink());
                let saved = match packed {
                    Some(p) if orig > 0 && !locked => Some((1.0 - p as f32 / orig as f32).clamp(0.0, 1.0)),
                    _ => None,
                };
                kv(ui, "Space saved", saved.map(|s| format!("{:.0}%", s * 100.0)).unwrap_or(if locked { "After password".into() } else { "—".into() }), if saved.is_some() { ink() } else { muted() });
                if let Some(s) = saved {
                    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                    ui.painter().rect_filled(bar, 3.0, soft());
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * s, 6.0)), 3.0, BLUE);
                }
                if has && !enc_any {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Encryption").size(12.5).color(muted()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Label::new(RichText::new("Add password").size(12.5).color(BLUE).underline()).sense(Sense::click())).clicked() {
                                self.in1.clear();
                                self.in2.clear();
                                self.dialog = Dialog::SetPassword;
                            }
                            ui.label(RichText::new("None ·").size(12.5).color(ink()));
                        });
                    });
                } else if has && !locked {
                    kv(ui, "Encryption", "Unlocked".into(), PURPLE);
                }
                if locked {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(lav())
                        .stroke(Stroke::new(1.0, lav_b()))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(18.0, 30.0), Sense::hover());
                                icons::draw(ui.painter(), Icon::Lock, pos2(r.center().x, r.top() + 9.0), 13.0, PURPLE);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(RichText::new("Password protected").strong().size(12.5).color(purple_d()));
                                    if ui.add(egui::Label::new(RichText::new("Enter password").size(12.5).color(PURPLE).underline()).sense(Sense::click())).clicked() {
                                        self.in1.clear();
                                        self.dialog = Dialog::Password(Act::Unlock);
                                    }
                                });
                            });
                        });
                }
                ui.add_space(12.0);
                let (sep, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(sep, 0.0, ln());
                ui.add_space(12.0);
                ui.label(RichText::new("THIS FOLDER").size(11.0).strong().color(muted()));
                ui.add_space(8.0);
                kv(ui, "Items", if has { format!("{folder_dirs} folders, {folder_files} files") } else { "—".into() }, ink());
                kv(ui, "Files size", if has { human(folder_size) } else { "—".into() }, ink());
                ui.add_space(8.0);
                egui::Frame::new().fill(soft()).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(r) = &single {
                        ui.horizontal(|ui| {
                            let (br, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            if r.is_dir {
                                icons::draw(ui.painter(), Icon::FolderFill, br.center(), 18.0, AMBER);
                            } else {
                                badge(ui.painter(), br.center(), &r.name, false, false);
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(RichText::new(&r.name).strong().size(13.0).color(ink()));
                                ui.label(RichText::new(r.full.replace('/', " / ")).size(11.0).color(muted()));
                            });
                        });
                        ui.add_space(4.0);
                        if !r.is_dir {
                            kv(ui, "Size", human(r.size), ink());
                            let packed = match r.packed {
                                Some(p) if r.size > 0 => format!("{} ({:.0}%)", human(p), (1.0 - p as f64 / r.size as f64).max(0.0) * 100.0),
                                Some(p) => human(p),
                                None => "—".into(),
                            };
                            kv(ui, "Packed", packed, ink());
                        }
                        kv(ui, "Modified", if r.modified.is_empty() { "—".into() } else { r.modified.clone() }, ink());
                        if !r.is_dir {
                            kv(ui, "CRC-32", r.crc.map(|c| format!("{c:08X}")).unwrap_or("—".into()), ink());
                        }
                    } else if sel_count > 1 {
                        ui.label(RichText::new(format!("{sel_count} items selected · {}", human(sel_size))).size(12.5).color(ink()));
                    } else {
                        ui.label(RichText::new("Select a file to see its size, dates and checksum here.").size(12.5).color(muted()));
                    }
                });
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(8.0);
                    let half = (ui.available_width() - 8.0) / 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if btn(ui, half, "Add files", None, bg(), ink(), has) {
                            self.add();
                        }
                        if btn(ui, half, "Test archive", None, bg(), ink(), has) {
                            self.test();
                        }
                    });
                    ui.add_space(2.0);
                    let w = ui.available_width();
                    if btn(ui, w, "Extract all", None, BLUE, Color32::WHITE, has) {
                        self.extract(false);
                    }
                });
            });
        // ---- table
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg())).show_inside(ui, |ui| {
            let w = ui.available_width();
            let x = ui.min_rect().left();
            let cols = |f: f32| x + w * f;
            let (hr, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
            let hf = FontId::proportional(11.5);
            // (label, anchor fraction, right-aligned)
            let heads = [("NAME", 0.0, false), ("SIZE", 0.445, true), ("PACKED", 0.54, true), ("RATIO", 0.625, true), ("TYPE", 0.648, false), ("MODIFIED", 0.775, false)];
            for (i, (label, f, right)) in heads.iter().enumerate() {
                let ax = if i == 0 { x + 12.0 } else { cols(*f) };
                let active = self.sort_col == i;
                let colr = if active { ink() } else { muted() };
                let rect = ui.painter().text(pos2(ax, hr.center().y), if *right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, *label, hf.clone(), colr);
                if active {
                    let ax2 = rect.right() + 8.0;
                    caret_sort(ui.painter(), pos2(ax2, hr.center().y), self.sort_asc);
                }
                let hit = ui.interact(rect.expand2(vec2(10.0, 10.0)), ui.id().with(("sort", i)), Sense::click());
                if hit.clicked() {
                    if self.sort_col == i {
                        self.sort_asc = !self.sort_asc;
                    } else {
                        self.sort_col = i;
                        self.sort_asc = true;
                    }
                }
            }
            ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0, ln()));

            if rows.is_empty() {
                let msg = if has { "Nothing here" } else { "Drop an archive here, or press Open\nzip · rar · 7z · iso · tar · gz · cab · cpio · lzh" };
                let r = ui.available_rect_before_wrap();
                ui.painter().text(r.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, msg, FontId::proportional(17.0), muted());
                if !has {
                    let b = Rect::from_center_size(r.center() + vec2(0.0, 20.0), vec2(150.0, 34.0));
                    let resp = ui.interact(b, ui.id().with("openbtn"), Sense::click());
                    ui.painter().rect_filled(b, 8.0, BLUE);
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, "Open archive…", FontId::proportional(14.0), Color32::WHITE);
                    if resp.clicked() {
                        self.pick_open(None);
                    }
                }
                return;
            }

            let mut clicked: Option<(String, bool)> = None;
            let mut opened: Option<String> = None;
            let mut drag_req: Option<String> = None;
            let mut menu_sel: Option<String> = None;
            let mut action: u8 = 0;
            let ctrl = ctx.input(|i| i.modifiers.command);
            egui::ScrollArea::vertical().auto_shrink([false, true]).show_rows(ui, 39.0, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for r in &rows[range] {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 39.0), Sense::click_and_drag());
                    let sel = self.selected.contains(&r.full);
                    let p = ui.painter();
                    if sel {
                        p.rect_filled(rect, 0.0, hilite());
                        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0.0, BLUE);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 0.0, hov());
                    }
                    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, soft()));
                    let cy = rect.center().y;
                    let f = FontId::proportional(13.5);
                    let name_col = if sel { onhi() } else { ink() };
                    if r.is_dir {
                        icons::draw(p, Icon::FolderFill, pos2(x + 28.0, cy), 17.0, AMBER);
                    } else {
                        badge(p, pos2(x + 28.0, cy), &r.name, sel, false);
                    }
                    let name_rect = p.with_clip_rect(Rect::from_min_max(rect.min, pos2(cols(0.37), rect.max.y))).text(pos2(x + 52.0, cy), Align2::LEFT_CENTER, &r.name, f.clone(), name_col);
                    if r.enc {
                        icons::draw(p, Icon::Lock, pos2(name_rect.right().min(cols(0.37) - 10.0) + 14.0, cy), 12.0, PURPLE);
                    }
                    let dash = "—".to_string();
                    let size = if r.is_dir { dash.clone() } else { human(r.size) };
                    let packed = r.packed.filter(|_| !r.is_dir).map(human).unwrap_or(dash.clone());
                    let ratio = match r.packed {
                        Some(pk) if !r.is_dir && r.size > 0 => format!("{:.0}%", (1.0 - pk as f64 / r.size as f64).max(0.0) * 100.0),
                        _ => dash.clone(),
                    };
                    let ty = type_of(&r.name, r.is_dir);
                    let ty_col = if ty == "No extension" { muted() } else { ink() };
                    p.text(pos2(cols(0.445), cy), Align2::RIGHT_CENTER, size, f.clone(), ink());
                    p.text(pos2(cols(0.54), cy), Align2::RIGHT_CENTER, packed, f.clone(), ink());
                    p.text(pos2(cols(0.625), cy), Align2::RIGHT_CENTER, ratio, f.clone(), ink());
                    p.text(pos2(cols(0.648), cy), Align2::LEFT_CENTER, ty, f.clone(), ty_col);
                    p.text(pos2(cols(0.775), cy), Align2::LEFT_CENTER, if r.modified.is_empty() { "—" } else { &r.modified }, f, ink());
                    if resp.clicked() {
                        clicked = Some((r.full.clone(), ctrl));
                    }
                    if resp.double_clicked() && r.is_dir {
                        opened = Some(r.full.clone());
                    } else if resp.double_clicked() {
                        clicked = Some((r.full.clone(), false));
                        action = 5;
                    }
                    if resp.drag_started() {
                        drag_req = Some(r.full.clone());
                    }
                    if resp.secondary_clicked() && !sel {
                        menu_sel = Some(r.full.clone());
                    }
                    resp.context_menu(|ui| {
                        for (label, a) in [("Preview", 1u8), ("Rename", 2), ("Delete", 3), ("Extract…", 4)] {
                            if ui.button(label).clicked() {
                                action = a;
                                ui.close();
                            }
                        }
                    });
                }
            });
            {
                let free = ui.available_rect_before_wrap();
                if free.height() > 110.0 {
                    let zw = (free.width() - 32.0).min(440.0);
                    let zh = (free.height() - 32.0).min(150.0);
                    let z = Rect::from_center_size(pos2(free.center().x, free.top() + 16.0 + zh / 2.0), vec2(zw, zh));
                    let st = Stroke::new(1.0, ln());
                    let c = [z.left_top(), z.right_top(), z.right_bottom(), z.left_bottom(), z.left_top()];
                    for k in 0..4 {
                        ui.painter().extend(egui::Shape::dashed_line(&[c[k], c[k + 1]], st, 5.0, 4.0));
                    }
                    let cx = z.center().x;
                    let cy = z.center().y;
                    icons::draw(ui.painter(), Icon::Download, pos2(cx, cy - 26.0), 20.0, muted());
                    let a = ui.painter().layout_no_wrap("Drop files here".into(), FontId::proportional(13.0), ink());
                    let b = ui.painter().layout_no_wrap(" to add them to this folder".into(), FontId::proportional(13.0), muted());
                    let tw = a.size().x + b.size().x;
                    let ax = cx - tw / 2.0;
                    let bx = ax + a.size().x;
                    ui.painter().galley(pos2(ax, cy - 2.0), a, ink());
                    ui.painter().galley(pos2(bx, cy - 2.0), b, muted());
                    if enc_any && self.password.is_empty() {
                        ui.painter().text(pos2(cx, cy + 22.0), Align2::CENTER_CENTER, "Sizes, ratios and dates show once the password is entered", FontId::proportional(12.0), muted());
                    }
                }
            }
            if let Some((full, add)) = clicked {
                self.status.clear();
                if add {
                    if !self.selected.remove(&full) {
                        self.selected.insert(full);
                    }
                } else {
                    self.selected.clear();
                    self.selected.insert(full);
                }
            }
            if let Some(m) = menu_sel {
                self.selected.clear();
                self.selected.insert(m);
            }
            match action {
                1 => self.view(&ctx),
                2 => self.open_rename(),
                3 if !self.selected.is_empty() => self.dialog = Dialog::ConfirmDelete,
                4 => self.extract(true),
                5 => self.view_file(&ctx, true),
                _ => {}
            }
            if let Some(full) = drag_req {
                let items: Vec<String> = if self.selected.contains(&full) { self.selected.iter().cloned().collect() } else { vec![full] };
                self.drag_out(frame, items);
            }
            if let Some(d) = opened {
                self.filter.clear();
                self.selected.clear();
                self.goto(d.split('/').map(String::from).collect());
            }
        });
    }
}

fn caret_sort(p: &egui::Painter, c: egui::Pos2, asc: bool) {
    let pts = if asc {
        vec![c + vec2(-4.0, 2.5), c + vec2(4.0, 2.5), c + vec2(0.0, -3.5)]
    } else {
        vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.5)]
    };
    p.add(egui::Shape::convex_polygon(pts, BLUE, Stroke::NONE));
}

fn app_icon() -> egui::IconData {
    let n = 64usize;
    let mut px = vec![0u8; n * n * 4];
    let seg = |x: f32, y: f32, a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
    };
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = 14.0;
            let (cx, cy) = (fx.clamp(r, n as f32 - r), fy.clamp(r, n as f32 - r));
            if ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() <= r {
                let z = seg(fx, fy, (19.0, 20.0), (45.0, 20.0)) < 3.2 || seg(fx, fy, (45.0, 20.0), (19.0, 44.0)) < 3.2 || seg(fx, fy, (19.0, 44.0), (45.0, 44.0)) < 3.2;
                let c = if z { [255, 255, 255, 255] } else { [37, 99, 235, 255] };
                let i = (y * n + x) * 4;
                px[i..i + 4].copy_from_slice(&c);
            }
        }
    }
    egui::IconData { rgba: px, width: n as u32, height: n as u32 }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--extract-one") {
        // test helper: --extract-one <archive> <dest-folder> <entry-path>
        let t = std::time::Instant::now();
        let r = archive::extract(&PathBuf::from(&args[i + 1]), &PathBuf::from(&args[i + 2]), &[args[i + 3].clone()], "");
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
        let ver = match args.get(i + 3).map(|s| s.as_str()) { Some("rar30") => rars::ArchiveVersion::Rar30, Some("rar20") => rars::ArchiveVersion::Rar20, Some("rar15") => rars::ArchiveVersion::Rar15, _ => rars::ArchiveVersion::Rar50 };
        let mut b = rars::Builder::new(ver).volume_size(Some(60_000));
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            b.add_path(&p, p.file_name().unwrap().to_string_lossy().as_bytes()).unwrap();
        }
        let r = b.write_volumes_to_path(&first, true, &rars::WriterResources::default(), None);
        println!("{:?}", r);
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        let (src, dest) = (PathBuf::from(&args[i + 1]), PathBuf::from(&args[i + 2]));
        println!("list: {:?}", archive::list(&src, "").map(|v| v.iter().map(|e| e.path.clone()).collect::<Vec<_>>()));
        println!("test: {:?}", archive::test(&src, ""));
        println!("extract: {:?}", archive::extract(&src, &dest, &[], ""));
        if args.get(i + 3).map(|s| s == "ops").unwrap_or(false) {
            let ops = dest.with_extension("ops.zip");
            let _ = std::fs::copy(&src, &ops);
            println!("add: {:?}", archive::add_files(&ops, &[src.clone()], "docs/", 6, ""));
            println!("delete: {:?}", archive::delete_entries(&ops, &["notes.txt".to_string()], ""));
            println!("encrypt: {:?}", archive::encrypt_zip(&ops, "pw", 6, ""));
            println!("list: {:?}", archive::list(&ops, "pw").map(|v| v.iter().map(|e| (e.path.clone(), e.encrypted)).collect::<Vec<_>>()));
            println!("test no pw: {:?}", archive::test(&ops, ""));
            println!("test pw: {:?}", archive::test(&ops, "pw"));
            println!("extract pw: {:?}", archive::extract(&ops, &dest.join("ops"), &[], "pw"));
            println!("split: {:?}", archive::split(&ops, 1));
            let plain = dest.with_extension("plain.zip");
            let _ = std::fs::copy(&src, &plain);
            println!("rename: {:?}", archive::rename_entry(&plain, "Reports", "Docs", ""));
            println!("mkdir: {:?}", archive::make_dir(&plain, "New", ""));
            println!("list: {:?}", archive::list(&plain, "").map(|v| v.iter().map(|e| e.path.clone()).collect::<Vec<_>>()));
            println!("read: {:?}", archive::read_entry(&plain, "notes.txt", "").map(|b| b.len()));
            for f in [archive::OutFmt::Rar, archive::OutFmt::SevenZ, archive::OutFmt::TarGz, archive::OutFmt::TarLz4] {
                let e = dest.with_extension(format!("edit.{}", f.ext()));
                let _ = archive::convert(&src, "", &e, f);
                println!("[{}] add: {:?}", f.label(), archive::add_files(&e, &[src.clone()], "docs/", 6, ""));
                println!("[{}] rename: {:?}", f.label(), archive::rename_entry(&e, "Reports", "Papers", ""));
                println!("[{}] mkdir: {:?}", f.label(), archive::make_dir(&e, "New", ""));
                println!("[{}] delete: {:?}", f.label(), archive::delete_entries(&e, &["notes.txt".to_string()], ""));
                println!("[{}] list: {:?}", f.label(), archive::list(&e, "").map(|v| v.iter().map(|x| x.path.clone()).collect::<Vec<_>>()));
                println!("[{}] test: {:?}", f.label(), archive::test(&e, ""));
                if f == archive::OutFmt::Rar {
                    println!("[RAR] encrypt: {:?}", archive::encrypt_zip(&e, "pw", 6, ""));
                    println!("[RAR] list no pw: {:?}", archive::list(&e, "").map(|v| v.iter().map(|x| (x.path.clone(), x.encrypted)).collect::<Vec<_>>()));
                    println!("[RAR] test pw: {:?}", archive::test(&e, "pw"));
                    println!("[RAR] extract pw: {:?}", archive::extract(&e, &dest.join("rarx"), &[], "pw"));
                }
            }
            for f in archive::OutFmt::ALL {
                let out = dest.with_extension(format!("conv.{}", f.ext()));
                let r = archive::convert(&src, "", &out, f);
                println!("convert {}: {:?} -> {:?}", f.label(), r, archive::list(&out, "").map(|v| v.len()));
            }
        }
        return Ok(());
    }
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());
    let mut vb = egui::ViewportBuilder::default().with_inner_size([1260.0, 780.0]).with_min_inner_size([1180.0, 600.0]).with_icon(std::sync::Arc::new(app_icon())).with_title("Zipper-R").with_decorations(false);
    if shot.is_some() {
        vb = vb.with_active(false);
        #[cfg(windows)]
        {
            vb = vb.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let opts = eframe::NativeOptions { viewport: vb, ..Default::default() };
    let first = args.iter().skip(1).find(|a| !a.starts_with("--") && Some(*a) != shot.as_ref()).map(PathBuf::from);
    let _ = Vec2::ZERO;
    eframe::run_native(
        "Zipper-R",
        opts,
        Box::new(move |cc| {
            DARK.store(load_dark() || std::env::args().any(|a| a == "--dark"), std::sync::atomic::Ordering::Relaxed);
            apply_theme(&cc.egui_ctx);
            let mut app = App::new(shot, load_recent());
            if let Some(dir) = config_dir() {
                match std::fs::read_to_string(dir.join("destinations.txt")) {
                    Ok(text) => app.destinations = text.lines().map(PathBuf::from).filter(|p| p.is_dir()).take(8).collect(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => app.fail(format!("Could not load recent destinations: {e}")),
                }
            }
            if let Some(p) = first {
                app.open(p);
            }
            Ok(Box::new(app))
        }),
    )
}


































