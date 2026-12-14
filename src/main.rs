#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod archive;
mod icons;
use icons::Icon;

use archive::Entry;
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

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
    preview: Option<(String, Body)>,
    quit: bool,
    banner_dismissed: bool,
    test_blocked: bool,
    force_locked: bool,
    pending_open: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Extract(bool),
    Test,
    View,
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

    fn quit_now(&mut self, ctx: &egui::Context) {
        self.quit = true;
        let _ = std::fs::remove_dir_all(self.tmp_dir());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn edit(&mut self, done: String, f: impl FnOnce(&std::path::Path) -> Result<(), String>) {
        if let Err(e) = self.begin_edit() {
            return self.fail(e);
        }
        let p = self.path.clone().unwrap();
        let r = f(&p);
        self.end_edit(r.is_ok());
        match r {
            Ok(()) => {
                self.refresh();
                self.ok(done);
            }
            Err(e) => self.fail(e),
        }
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
        let Some(p) = self.path.clone() else { return };
        if self.selected.len() != 1 {
            return self.fail("Select one file to preview".into());
        }
        let full = self.selected.iter().next().unwrap().clone();
        let Some(e) = self.entries.iter().find(|e| e.path == full && !e.is_dir).cloned() else {
            return self.fail("Select a file (not a folder) to preview".into());
        };
        if e.size > 30 * 1024 * 1024 {
            return self.fail("That file is over 30 MB — extract it instead of previewing".into());
        }
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(Act::View);
            return;
        }
        let bytes = match archive::read_entry(&p, &full, &self.pw()) {
            Ok(b) => b,
            Err(e) => {
                if self.pw_err(&e) {
                    self.in1.clear();
                    self.dialog = Dialog::Password(Act::View);
                    return;
                }
                return self.fail(format!("Preview failed: {e}"));
            }
        };
        let name = full.rsplit('/').next().unwrap_or(&full).to_string();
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
            Body::Msg(format!("No preview for this kind of file ({}). Use Extract to open it.", human(e.size)))
        };
        self.preview = Some((name, body));
    }

    fn drag_out(&mut self, _frame: &eframe::Frame, _items: Vec<String>) {
        // `drag` uses GTK directly on Linux, but eframe is backed by winit and
        // cannot provide the ApplicationWindow that `drag::start_drag` requires.
        #[cfg(target_os = "linux")]
        {
            self.fail("Dragging files out is not supported on Linux.".into());
            return;
        }

        #[cfg(not(target_os = "linux"))]
        {
        let Some(p) = self.path.clone() else { return };
        let tmp = match archive::extract_to_temp(&p, &_items, &self.pw()) {
            Ok(t) => t,
            Err(e) => return self.fail(format!("Could not prepare files to drag: {e}")),
        };
        let files: Vec<PathBuf> = _items.iter().map(|i| tmp.join(i)).collect();
        let mut png = Vec::new();
        let _ = image::RgbaImage::from_pixel(32, 32, image::Rgba([37, 99, 235, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        if let Err(e) = drag::start_drag(_frame, drag::DragItem::Files(files), drag::Image::Raw(png), |_, _| {}, drag::Options::default()) {
            self.fail(format!("Dragging out failed: {e}"));
        }
        }
    }

    fn open(&mut self, p: PathBuf) {
        self.open_pw(p, String::new());
    }

    fn open_pw(&mut self, p: PathBuf, pw: String) {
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
            .add_filter("Archives", &["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz4", "cab", "iso", "jar", "cbz", "cbr", "docx", "xlsx", "pptx", "epub", "apk", "war", "whl", "wim", "arj", "lzh", "cpio", "rpm", "deb", "vhd", "dmg"])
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
        let Some(p) = self.path.clone() else { return };
        let sel: Vec<String> = if selected_only { self.selected.iter().cloned().collect() } else { vec![] };
        let Some(dir) = rfd::FileDialog::new().set_title("Extract to…").pick_folder() else { return };
        match archive::extract(&p, &dir, &sel, &self.pw()) {
            Ok(()) => self.ok(format!("Extracted to {}", dir.display())),
            Err(e) => {
                if self.pw_err(&e) {
                    self.in1.clear();
                    self.dialog = Dialog::Password(Act::Extract(selected_only));
                } else {
                    self.fail(format!("Extract failed: {e}"))
                }
            }
        }
    }

    fn test(&mut self) {
        let Some(p) = self.path.clone() else { return };
        if self.needs_password() {
            self.test_blocked = true;
            return self.fail("Last test: password required".into());
        }
        match archive::test(&p, &self.pw()) {
            Ok(()) => {
                self.test_blocked = false;
                self.ok("Archive is OK — no errors found".into())
            }
            Err(e) => {
                if self.pw_err(&e) {
                    self.test_blocked = true;
                    self.fail("Last test: password required".into())
                } else {
                    self.fail(format!("Last test: {}", e.to_lowercase()))
                }
            }
        }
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
            [".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst", ".lz4", ".cab", ".iso", ".jar", ".cbz", ".cbr", ".epub", ".apk", ".whl", ".wim", ".arj", ".lzh", ".cpio", ".rpm", ".deb"].iter().any(|e| n.ends_with(e))
        };
        if self.path.is_none() || (files.len() == 1 && is_archive(&files[0])) {
            self.open(files[0].clone());
        } else {
            self.add_paths(files);
        }
    }

    fn delete(&mut self) {
        let sel: Vec<String> = self.selected.iter().cloned().collect();
        if let Err(e) = self.begin_edit() {
            return self.fail(e);
        }
        let p = self.path.clone().unwrap();
        let r = archive::delete_entries(&p, &sel, &self.pw());
        self.end_edit(r.is_ok());
        match r {
            Ok(()) => {
                self.refresh();
                self.ok(format!("Deleted {} item(s) — Save to keep the change", sel.len()));
            }
            Err(e) => self.fail(e),
        }
    }

    fn encrypt(&mut self, pw: &str) {
        if let Err(e) = self.begin_edit() {
            return self.fail(e);
        }
        let p = self.path.clone().unwrap();
        let r = archive::encrypt_zip(&p, pw, self.level(), &self.pw());
        self.end_edit(r.is_ok());
        match r {
            Ok(()) => {
                self.password = pw.to_string();
                self.refresh();
                self.ok("Archive encrypted — Save to keep the change".into());
            }
            Err(e) => self.fail(e),
        }
    }

    fn undo_redo(&mut self, undo: bool) {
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
        let Some(cur) = self.path.clone() else { return };
        let fmt = archive::OutFmt::ALL[self.fmt_idx.min(archive::OutFmt::ALL.len() - 1)];
        let name = self.source.as_ref().and_then(|s| s.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or("archive".into());
        let stem = name.split('.').next().unwrap_or("archive").to_string();
        let last = fmt.ext().rsplit('.').next().unwrap_or("zip");
        let Some(mut dest) = rfd::FileDialog::new().set_title("Save as").set_file_name(format!("{stem}.{}", fmt.ext())).add_filter(fmt.label(), &[last]).save_file() else { return };
        if !dest.to_string_lossy().to_lowercase().ends_with(fmt.ext()) {
            dest = PathBuf::from(format!("{}.{}", dest.display(), fmt.ext()));
        }
        match archive::convert(&cur, &self.pw(), &dest, fmt) {
            Ok(()) => self.ok(format!("Saved a {} copy: {}", fmt.label(), dest.display())),
            Err(e) => self.fail(format!("Save as failed: {e}")),
        }
    }

    fn split(&mut self, mb: u64) {
        let Some(p) = self.source.clone() else { return };
        match archive::split(&p, mb) {
            Ok(n) => self.ok(format!("Split into {n} part(s) next to the original")),
            Err(e) => self.fail(e),
        }
    }

    /// Shows the small pop-up windows (password, split size, delete confirmation, settings…).
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.dialog == Dialog::None {
            return;
        }
        let d = self.dialog;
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
            Dialog::ConfirmClose | Dialog::None => "",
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
                Dialog::ConfirmClose | Dialog::None => {}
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
                Dialog::Password(act) => {
                    self.password = self.in1.clone();
                    match act {
                        Act::Open => {
                            if let Some(p) = self.pending_open.take() {
                                let pw = self.in1.clone();
                                self.open_pw(p, pw);
                            }
                        }
                        Act::Extract(s) => self.extract(s),
                        Act::Test => self.test(),
                        Act::View => self.view(ctx),
                        Act::Unlock => {
                            self.test_blocked = false;
                            self.test();
                        }
                    }
                }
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
                Dialog::Settings | Dialog::ConfirmClose | Dialog::None => {}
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
    let (rect, resp) = ui.allocate_exact_size(vec2(74.0, 66.0), Sense::click());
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
                    if let Some(n) = &fname {
                        let shown: String = if n.chars().count() > 60 { format!("{}…", n.chars().take(58).collect::<String>()) } else { n.clone() };
                        ui.label(RichText::new(shown).size(13.0).color(Color32::from_gray(170)));
                    }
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

        // ---- close warning
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.dirty() && !self.quit {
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
                        ui.label(RichText::new(&self.status).color(col));
                    } else if let Some(n) = &fname {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                        icons::draw(ui.painter(), Icon::Download, r.center(), 12.0, muted());
                        let loc = parent_name.clone().unwrap_or_default();
                        ui.label(RichText::new(format!("{loc} › {n}")).size(12.0).color(muted()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn(ui, 200.0, "Extract selected", Some(Icon::Download), BLUE, Color32::WHITE, has && sel_count > 0) {
                            self.extract(true);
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
                    if tool(ui, Icon::Share, ink(), "Share", has) {
                        self.fail("Sharing isn't available yet".into());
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
                            self.ok("Open an archive, pick items, then Extract. Drag & drop works too.".into());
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
                    let last = self.cwd.len();
                    let col = |i: usize| if i == last { ink() } else { ink() };
                    let root_shown: String = if root.chars().count() > 36 { format!("{}…", root.chars().take(34).collect::<String>()) } else { root.clone() };
                    let (dr, _) = c.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    icons::draw(c.painter(), Icon::Doc, dr.center(), 14.0, muted());
                    if c.add(egui::Label::new(RichText::new(&root_shown).size(13.0).color(col(0))).sense(Sense::click())).clicked() {
                        jump = Some(0);
                    }
                    for (i, part) in self.cwd.iter().enumerate() {
                        let (cr, _) = c.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                        icons::draw(c.painter(), Icon::Chevron, cr.center(), 12.0, muted());
                        if c.add(egui::Label::new(RichText::new(part).size(13.0).color(col(i + 1))).sense(Sense::click())).clicked() {
                            jump = Some(i + 1);
                        }
                    }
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
                        let rest = if self.test_blocked { "Enter the password to test or extract files. The last test stopped because no password was given." } else { "Enter the password to test or extract files." };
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
                let msg = if has { "Nothing here" } else { "Drop an archive here, or press Open\nzip · rar · 7z · tar · gz · bz2 · xz · zst · lz4" };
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
                        action = 1;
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
            let mut app = App {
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
                recent: load_recent(),
                preview: None,
                quit: false,
                banner_dismissed: false,
                test_blocked: false,
                force_locked: false,
                pending_open: None,
                sort_col: 0,
                sort_asc: true,
                expanded: HashSet::new(),
                base: vec![],
            };
            if let Some(p) = first {
                app.open(p);
            }
            Ok(Box::new(app))
        }),
    )
}



























