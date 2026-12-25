//! Opening, previewing, extracting and passwords.

use crate::*;

impl App {
    pub(crate) fn show_preview(
        &mut self,
        _ctx: &egui::Context,
        name: String,
        bytes: Vec<u8>,
        size: u64,
    ) {
        let ext = name
            .rsplit_once('.')
            .map(|x| x.1.to_lowercase())
            .unwrap_or_default();
        let is_text =
            !bytes[..bytes.len().min(8000)].contains(&0) && std::str::from_utf8(&bytes).is_ok();
        let body = if is_text {
            let s = String::from_utf8_lossy(&bytes);
            let text: String = s.chars().take(200_000).collect();
            Body::Text(preview::highlight(&text, &ext, dk()))
        } else if bytes.is_empty() {
            Body::Msg(format!("This file is empty ({}).", human(size)))
        } else {
            Body::Hex(preview::hex_dump(&bytes, 256 * 1024))
        };
        self.preview_pdf = None;
        self.preview_zoom = 0.0;
        self.preview = Some((name, body));
    }

    pub(crate) fn show_preview_image(
        &mut self,
        ctx: &egui::Context,
        name: String,
        w: usize,
        h: usize,
        rgba: Vec<u8>,
        note: String,
    ) {
        let tex = ctx.load_texture(
            &name,
            egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
            Default::default(),
        );
        self.preview_zoom = 0.0;
        self.preview = Some((
            name,
            Body::Image {
                tex,
                w: w as f32,
                h: h as f32,
                note,
            },
        ));
    }
    pub(crate) fn open_rename(&mut self) {
        if self.selected.len() != 1 {
            return self.fail("Select one item to rename".into());
        }
        let full = self.selected.iter().next().unwrap().clone();
        self.in1 = full.rsplit('/').next().unwrap_or(&full).to_string();
        self.dialog = Dialog::Rename;
    }

    pub(crate) fn valid_name(&mut self) -> Option<String> {
        let n = self.in1.trim().to_string();
        if n.is_empty() || n.contains('/') || n.contains('\\') {
            self.fail("Enter a name without slashes".into());
            return None;
        }
        Some(n)
    }

    pub(crate) fn do_rename(&mut self) {
        let Some(old) = self.selected.iter().next().cloned() else {
            return;
        };
        let Some(name) = self.valid_name() else {
            return;
        };
        let new = match old.rsplit_once('/') {
            Some((par, _)) => format!("{par}/{name}"),
            None => name,
        };
        if self.entries.iter().any(|e| e.path == new) {
            return self.fail("An item with that name already exists".into());
        }
        let pw = self.pw();
        self.edit("Renamed — Save to keep the change".into(), move |p| {
            archive::rename_entry(p, &old, &new, &pw)
        });
    }

    pub(crate) fn do_new_folder(&mut self) {
        let Some(name) = self.valid_name() else {
            return;
        };
        let prefix = if self.cwd.is_empty() {
            String::new()
        } else {
            format!("{}/", self.cwd.join("/"))
        };
        let full = format!("{prefix}{name}");
        if self.entries.iter().any(|e| e.path == full) {
            return self.fail("An item with that name already exists".into());
        }
        let pw = self.pw();
        self.edit(
            "Folder created — Save to keep the change".into(),
            move |p| archive::make_dir(p, &full, &pw),
        );
    }

    pub(crate) fn view(&mut self, ctx: &egui::Context) {
        self.view_file(ctx, false);
    }

    pub(crate) fn view_file(&mut self, ctx: &egui::Context, open_default: bool) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        if self.selected.len() != 1 {
            return self.fail("Select one file to preview".into());
        }
        let full = self.selected.iter().next().unwrap().clone();
        let Some(e) = self
            .entries
            .iter()
            .find(|e| e.path == full && !e.is_dir)
            .cloned()
        else {
            return self.fail("Select a file (not a folder) to preview".into());
        };
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(if open_default {
                Act::OpenFile
            } else {
                Act::View
            });
            return;
        }
        let name = full.rsplit('/').next().unwrap_or(&full).to_string();
        let ext = name
            .rsplit_once('.')
            .map(|x| x.1.to_lowercase())
            .unwrap_or_default();
        let cap = archive::preview_cap(&ext);
        let picture = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "pdf");
        // Other picture formats (WebP, TIFF, ...) open in your default app; everything else can be shown here
        // (colored text, or a hex view for binary files).
        let other_image = matches!(
            ext.as_str(),
            "webp" | "ico" | "tif" | "tiff" | "heic" | "avif" | "svg"
        );
        let in_app = !open_default && !other_image && e.size <= cap;
        let pw = self.pw();
        self.snap_n += 1;
        let n = self.snap_n;
        {
            let (ctx, full) = (ctx.clone(), full.clone());
            self.retry = Some(Box::new(move |a| {
                a.selected = HashSet::from([full.clone()]);
                a.view_file(&ctx, open_default);
            }));
        }
        let packed = e.packed;
        if in_app && picture {
            let (name2, is_pdf) = (name.clone(), ext == "pdf");
            self.spawn_job("Preparing preview", &name, e.size, 1, move || {
                progress::set_packed(packed.map(|pk| (full.clone(), pk)));
                let r = archive::read_entry_capped(&p, &full, &pw, cap).and_then(|b| {
                    if is_pdf {
                        let bytes = Arc::new(b);
                        let (w, h, px, count) = preview::pdf_page(bytes.to_vec(), 0)?;
                        let note = format!("(page 1 of {count})");
                        Ok((
                            w,
                            h,
                            px,
                            note,
                            Some(PdfInfo {
                                bytes,
                                page: 0,
                                count,
                            }),
                        ))
                    } else {
                        preview::decode_image(&b).map(|(w, h, px)| (w, h, px, String::new(), None))
                    }
                });
                JobOut::PreviewImage(r.map(|(w, h, px, note, pdf)| (name2, w, h, px, note, pdf)))
            });
        } else if in_app {
            let (size, name2) = (e.size, name.clone());
            self.spawn_job("Preparing preview", &name, e.size, 1, move || {
                progress::set_packed(packed.map(|pk| (full.clone(), pk)));
                JobOut::Preview(
                    archive::read_entry_capped(&p, &full, &pw, cap).map(|b| (name2, b, size)),
                )
            });
        } else {
            if is_risky(&ext) {
                return self.fail("For safety, programs and scripts aren't opened from inside an archive — extract it first".into());
            }
            if can_contain_macros(&ext) && !self.macro_ok {
                // Asked once; "Open" in the warning comes back here with `macro_ok` set.
                self.dialog = Dialog::MacroWarn;
                return;
            }
            self.macro_ok = false;
            let tmp = self.tmp_dir().join("open").join(n.to_string());
            self.open_map
                .insert(tmp.join(&full), (p.clone(), full.clone(), pw.clone()));
            self.spawn_job("Extracting to open", &name, e.size, 1, move || {
                progress::set_packed(packed.map(|pk| (full.clone(), pk)));
                let r = archive::extract(&p, &tmp, std::slice::from_ref(&full), &pw)
                    .map(|_| tmp.join(&full));
                if let Ok(file) = &r {
                    extraction::copy_zone(&p, file);
                }
                JobOut::Open(r)
            });
        }
    }
    pub(crate) fn drag_out(&mut self, frame: &eframe::Frame, items: Vec<String>) {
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
        let _ = image::RgbaImage::from_pixel(32, 32, image::Rgba([37, 99, 235, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        #[cfg(not(target_os = "linux"))]
        if let Err(e) = drag::start_drag(
            frame,
            drag::DragItem::Files(files),
            drag::Image::Raw(png),
            |_, _| {},
            drag::Options::default(),
        ) {
            self.fail(format!("Dragging out failed: {e}"));
        }
        #[cfg(target_os = "linux")]
        {
            let _ = (frame, files, png);
            self.fail(
                "Dragging files out isn't available on Linux yet — use Extract instead".into(),
            );
        }
    }

    pub(crate) fn open(&mut self, p: PathBuf) {
        self.open_pw(p, String::new());
    }

    /// Reads the file list in the background, so a huge archive or a slow disk never freezes the window.
    pub(crate) fn open_pw(&mut self, p: PathBuf, pw: String) {
        if self.busy() {
            return;
        }
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.spawn_job("Opening archive", &name, 0, 0, move || {
            progress::note("Reading the file list…");
            let listing = archive::list(&p, &pw);
            JobOut::Opened(p, pw, listing)
        });
    }

    pub(crate) fn finish_open(
        &mut self,
        p: PathBuf,
        pw: String,
        listing: Result<Vec<Entry>, String>,
    ) {
        match listing {
            Ok(v) => {
                if self.shot.is_none() {
                    self.remember(&p);
                    // Temporary files from an earlier crash: ask before removing anything.
                    let found = archive::find_leftovers(&p, Duration::from_secs(5));
                    if !found.is_empty() && self.leftover_asked.insert(p.clone()) {
                        self.leftovers = found;
                        self.dialog = Dialog::Leftovers;
                    }
                    if self.save_pw && !pw.is_empty() {
                        let label = p
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        if let Err(e) = self.vault.add(&label, &pw) {
                            self.fail(format!("Could not save the password: {e}"));
                        }
                    }
                }
                self.drop_nested();
                self.install_listing(p, pw, v);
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

    /// Makes `p` (already listed) the archive on screen.
    pub(crate) fn install_listing(&mut self, p: PathBuf, pw: String, mut v: Vec<Entry>) {
        v.retain(|e| !e.path.is_empty() && e.path != ".");
        self.status.clear();
        self.error = false;
        let mut tops: BTreeSet<String> = BTreeSet::new();
        for e in &v {
            tops.insert(e.path.split('/').next().unwrap_or("").to_string());
        }
        let single = tops.len() == 1 && v.iter().any(|e| e.path.contains('/') || e.is_dir);
        self.base = if single {
            tops.into_iter().collect()
        } else {
            vec![]
        };
        self.cwd = self.base.clone();
        self.expanded.clear();
        self.entries = v;
        self.back.clear();
        self.fwd.clear();
        self.selected.clear();
        self.filter.clear();
        self.source = Some(p.clone());
        self.undo.clear();
        self.redo.clear();
        self.saved_depth = 0;
        self.password = pw;
        self.banner_dismissed = false;
        self.force_locked = false;
        self.test_blocked = false;
        self.legacy_names =
            archive::kind(&p) == archive::Kind::Zip && archive::zip_has_legacy_names(&p);
        self.path = Some(p);
    }

    // ---- archives inside archives -------------------------------------------------------

    pub(crate) fn double_click_open(&mut self, ctx: &egui::Context) {
        let one = if self.selected.len() == 1 {
            self.selected.iter().next().cloned()
        } else {
            None
        };
        if let Some(full) = one
            && is_archive_name(&full)
            && self.entries.iter().any(|e| e.path == full && !e.is_dir)
        {
            return self.open_nested_entry(full);
        }
        self.view_file(ctx, true);
    }

    pub(crate) fn open_nested_entry(&mut self, full: String) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(Act::OpenFile);
            return;
        }
        let pw = self.pw();
        let name = full.rsplit('/').next().unwrap_or(&full).to_string();
        let size = self
            .entries
            .iter()
            .find(|e| e.path == full)
            .map_or(0, |e| e.size);
        let packed = self
            .entries
            .iter()
            .find(|e| e.path == full)
            .and_then(|e| e.packed);
        self.spawn_job(
            "Opening archive inside the archive",
            &name.clone(),
            size,
            1,
            move || {
                progress::set_packed(packed.map(|pk| (full.clone(), pk)));
                let r = archive::open_nested(&p, &full, &pw);
                JobOut::Nested(name, r)
            },
        );
    }

    pub(crate) fn push_nested(&mut self, label: String, file: PathBuf, entries: Vec<Entry>) {
        let parent_name = self.display_name();
        let saved = SavedView {
            path: self.path.take(),
            source: self.source.take(),
            entries: std::mem::take(&mut self.entries),
            cwd: std::mem::take(&mut self.cwd),
            base: std::mem::take(&mut self.base),
            back: std::mem::take(&mut self.back),
            fwd: std::mem::take(&mut self.fwd),
            selected: std::mem::take(&mut self.selected),
            expanded: std::mem::take(&mut self.expanded),
            password: std::mem::take(&mut self.password),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            saved_depth: self.saved_depth,
            filter: std::mem::take(&mut self.filter),
            force_locked: self.force_locked,
            banner_dismissed: self.banner_dismissed,
            test_blocked: self.test_blocked,
        };
        let root = file
            .ancestors()
            .find(|a| {
                a.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("zipper-nested-"))
            })
            .map(Path::to_path_buf);
        self.nested.push(NestedFrame {
            parent_name,
            label,
            temp_root: root.unwrap_or_else(|| file.clone()),
            saved,
        });
        self.install_listing(file, String::new(), entries);
    }

    /// Leaves the archive inside an archive and shows the outer one again.
    pub(crate) fn pop_nested(&mut self) {
        let Some(frame) = self.nested.pop() else {
            return;
        };
        let s = frame.saved;
        self.path = s.path;
        self.source = s.source;
        self.entries = s.entries;
        self.cwd = s.cwd;
        self.base = s.base;
        self.back = s.back;
        self.fwd = s.fwd;
        self.selected = s.selected;
        self.expanded = s.expanded;
        self.password = s.password;
        self.undo = s.undo;
        self.redo = s.redo;
        self.saved_depth = s.saved_depth;
        self.filter = s.filter;
        self.force_locked = s.force_locked;
        self.banner_dismissed = s.banner_dismissed;
        self.test_blocked = s.test_blocked;
        let _ = std::fs::remove_dir_all(&frame.temp_root);
    }

    /// Forgets the nested levels without restoring them (another archive is being opened).
    pub(crate) fn drop_nested(&mut self) {
        for f in self.nested.drain(..) {
            let _ = std::fs::remove_dir_all(&f.temp_root);
        }
    }

    /// Name shown at the root of the breadcrumb: `outer.zip › inner.zip` when nested.
    pub(crate) fn display_name(&self) -> String {
        match self.nested.last() {
            Some(f) => format!("{} › {}", f.parent_name, f.label),
            None => self
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn fail(&mut self, m: String) {
        self.status = m;
        self.error = true;
    }
    pub(crate) fn ok(&mut self, m: String) {
        self.status = m;
        self.error = false;
    }

    pub(crate) fn pick_open(&mut self, dir: Option<PathBuf>) {
        let mut d = rfd::FileDialog::new()
            .add_filter(
                "Archives",
                &[
                    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst",
                    "tzst", "lz4", "cab", "iso", "jar", "cbz", "cbr", "docx", "xlsx", "pptx",
                    "epub", "apk", "war", "whl", "wim", "arj", "lzh", "lha", "sit", "cpio", "rpm",
                    "deb", "udeb", "a", "ar", "lib", "vhd", "dmg",
                ],
            )
            .add_filter("All files", &["*"]);
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        match d.pick_files().unwrap_or_default().as_slice() {
            [] => {}
            [one] => self.open(one.clone()),
            many => self.start_batch_dialog(many.to_vec()),
        }
    }

    pub(crate) fn goto(&mut self, to: Vec<String>) {
        if to != self.cwd {
            self.back.push(std::mem::replace(&mut self.cwd, to));
            self.fwd.clear();
        }
    }

    pub(crate) fn submit_password(&mut self, act: Act, ctx: &egui::Context) {
        if self.in1.is_empty() {
            self.dialog = Dialog::Password(act);
            self.fail("Enter a password or cancel to provide it later".into());
            return;
        }
        self.password = std::mem::take(&mut self.in1);
        self.dialog = Dialog::None;
        if self.save_pw
            && act != Act::Open
            && let Some(p) = self.path.clone()
            && archive::check_password(&p, &self.entries, &self.password)
        {
            let label = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if let Err(e) = self.vault.add(&label, &self.password) {
                self.fail(format!("Could not save the password: {e}"));
            }
        }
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
            Act::Checksums => self.checksums(),
            Act::Unlock => {
                self.test_blocked = false;
                self.ok("Password saved for this archive - ready to extract or preview".into());
            }
        }
    }

    pub(crate) fn needs_password(&self) -> bool {
        self.password.is_empty() && (archive::is_encrypted(&self.entries) || self.force_locked)
    }

    /// True when an error says the archive needs a password we do not have yet.
    pub(crate) fn pw_err(&mut self, e: &str) -> bool {
        if self.password.is_empty() && e.to_lowercase().contains("password") {
            self.force_locked = true;
            true
        } else {
            false
        }
    }

    pub(crate) fn extract(&mut self, selected_only: bool) {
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
        if self.extract_destination.is_empty()
            && let Some(dir) = self.destinations.first()
        {
            self.extract_destination = dir.to_string_lossy().to_string();
        }
        self.dialog = Dialog::Extract(selected_only);
    }

    pub(crate) fn extract_to(
        &mut self,
        p: PathBuf,
        dir: PathBuf,
        sel: Vec<String>,
        selected_only: bool,
    ) {
        if self.busy() {
            return;
        }
        {
            let (p, dir, sel) = (p.clone(), dir.clone(), sel.clone());
            self.retry = Some(Box::new(move |a| {
                a.extract_to(p.clone(), dir.clone(), sel.clone(), selected_only)
            }));
        }
        let all = sel.is_empty();
        let Some(total) = self
            .entries
            .iter()
            .filter(|e| !e.is_dir && (all || archive::matches(&e.path, &sel)))
            .try_fold(0u64, |total, e| total.checked_add(e.size))
        else {
            return self.fail("Extracted size exceeds the supported limit".into());
        };
        let dir = if self.extract_smart {
            extraction::smart_destination(&p, &self.entries, &sel, &dir)
        } else {
            dir
        };
        let pw = self.pw();
        let entries = self.entries.clone();
        let policy = self.extract_policy;
        let open_folder = self.extract_open;
        let files = self
            .entries
            .iter()
            .filter(|e| !e.is_dir && (all || archive::matches(&e.path, &sel)))
            .count();
        self.spawn_job(
            "Extracting",
            &format!("To {}", dir.display()),
            total,
            files,
            move || {
                JobOut::Extract(
                    extraction::run(&p, &dir, &sel, &pw, &entries, policy),
                    selected_only,
                    open_folder,
                )
            },
        );
    }

    pub(crate) fn test(&mut self) {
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
        self.spawn_job(
            "Testing archive",
            "Verifying file contents",
            self.entries.iter().map(|e| e.size).sum(),
            self.entries.iter().filter(|e| !e.is_dir).count(),
            move || JobOut::Test(archive::test(&p, &pw)),
        );
    }
    pub(crate) fn level(&self) -> u8 {
        [0, 1, 6, 9][self.level_idx.min(3)]
    }

    /// Re-read the archive after it changed, keeping the current folder.
    pub(crate) fn refresh(&mut self) {
        let Some(p) = self.path.clone() else { return };
        match archive::list(&p, &self.password) {
            Ok(mut v) => {
                v.retain(|e| !e.path.is_empty() && e.path != ".");
                self.entries = v;
                self.selected.clear();
                let c = self.cwd.join("/");
                if !self.cwd.is_empty()
                    && !self
                        .entries
                        .iter()
                        .any(|e| e.path == c || e.path.starts_with(&format!("{c}/")))
                {
                    self.cwd = self.base.clone();
                }
            }
            Err(e) => self.fail(format!("Could not read archive: {e}")),
        }
    }

    pub(crate) fn tmp_dir(&self) -> PathBuf {
        std::env::temp_dir().join(format!("zipper-{}", std::process::id()))
    }

    pub(crate) fn dirty(&self) -> bool {
        self.undo.len() != self.saved_depth
    }

    /// Password to use for reading (only when the archive really is protected).
    pub(crate) fn pw(&self) -> String {
        if archive::is_encrypted(&self.entries) || self.force_locked {
            self.password.clone()
        } else {
            String::new()
        }
    }

    pub(crate) fn snapshot(&mut self) -> Result<PathBuf, String> {
        let cur = self.path.clone().ok_or("Open an archive first")?;
        self.snap_n += 1;
        let dir = self.tmp_dir().join("snaps");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let s = dir.join(format!("snap{}.bin", self.snap_n));
        std::fs::copy(&cur, &s).map_err(|e| e.to_string())?;
        Ok(s)
    }

    /// Edits happen on a private working copy so Save / Undo / Redo can work.
    pub(crate) fn begin_edit(&mut self) -> Result<(), String> {
        if !self.nested.is_empty() {
            return Err("An archive opened from inside another archive is read-only — extract it first to change it".into());
        }
        let src = self.source.clone().ok_or("Open an archive first")?;
        if archive::kind(&src) == archive::Kind::Rar && !self.rar_enabled {
            return Err("Changing a RAR archive writes a new RAR file. Turn on \"Allow creating RAR archives\" in Settings > Advanced, or use Save as to convert it to ZIP or 7z first".into());
        }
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

    pub(crate) fn end_edit(&mut self, ok: bool) {
        if !ok && let Some(s) = self.undo.pop() {
            let _ = std::fs::remove_file(s);
        }
    }

    /// Previous / Next in the PDF preview: draws that page in the background.
    pub(crate) fn goto_pdf_page(&mut self, page: usize) {
        let Some(info) = self.preview_pdf.clone() else {
            return;
        };
        let Some((name, _)) = &self.preview else {
            return;
        };
        let name = name.clone();
        if page >= info.count || self.job.is_some() {
            return;
        }
        let label = name.clone();
        self.spawn_job("Drawing page", &label, 0, 0, move || {
            let r = preview::pdf_page(info.bytes.to_vec(), page).map(|(w, h, px, count)| {
                let note = format!("(page {} of {count})", page + 1);
                (
                    name,
                    w,
                    h,
                    px,
                    note,
                    Some(PdfInfo {
                        bytes: info.bytes.clone(),
                        page,
                        count,
                    }),
                )
            });
            JobOut::PreviewImage(r)
        });
    }
}
