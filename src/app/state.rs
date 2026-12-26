//! Window state: creating the app, background jobs and their results.

use crate::*;

impl App {
    pub(crate) fn new(shot: Option<String>, recent: Vec<PathBuf>) -> Self {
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
            extract_smart: load_setting("smart").as_deref() != Some("0"),
            batch_files: vec![],
            batch_dest: None,
            batch_summary: String::new(),
            nested: vec![],
            sums_text: vec![],
            sums_msg: String::new(),
            save_pw: load_setting("savepw").as_deref() == Some("1"),
            vault: vault::Vault::new(&config_dir().unwrap_or_default().join("passwords.bin")),
            saved_list: vec![],
            name_enc: archive::NameEnc::Auto,
            legacy_names: false,
            preview_zoom: 0.0,
            preview_pdf: None,
            update_msg: String::new(),
            update_url: None,
            last_destination: None,
            preview: None,
            quit: false,
            banner_dismissed: false,
            test_blocked: false,
            force_locked: false,
            pending_open: None,
            create: None,
            rar_enabled: load_setting("rar") == Some("1".into()),
            add_folder: false,
            retry: None,
            cli: None,
            watches: vec![],
            open_map: Default::default(),
            update_idx: None,
            macro_ok: false,
            logo_tex: None,
            last_watch_check: Instant::now(),
            shell_menu: false,
            shell_assoc: false,
            limit_msg: String::new(),
            leftovers: vec![],
            leftover_asked: HashSet::new(),
            limits_on: load_setting("bomb").as_deref() != Some("0"),
            max_ratio: load_setting("ratio")
                .and_then(|r| r.parse().ok())
                .filter(|r: &u64| *r >= 2)
                .unwrap_or(progress::DEFAULT_RATIO),
            motw_on: load_setting("motw").as_deref() != Some("0"),
            job: None,
            sort_col: 0,
            sort_asc: true,
            expanded: HashSet::new(),
            base: vec![],
        }
    }

    pub(crate) fn toggle_dark(&mut self, ctx: &egui::Context) {
        let now = !dk();
        DARK.store(now, std::sync::atomic::Ordering::Relaxed);
        save_dark(now);
        apply_theme(ctx);
    }

    pub(crate) fn remember(&mut self, p: &PathBuf) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.clone());
        self.recent.truncate(8);
        if let Some(f) = recent_path() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let list: Vec<String> = self
                .recent
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect();
            let _ = std::fs::write(f, list.join("\n"));
        }
    }

    pub(crate) fn remember_destination(&mut self, path: &Path) -> Result<(), String> {
        self.destinations.retain(|p| p != path);
        self.destinations.insert(0, path.to_path_buf());
        self.destinations.truncate(8);
        let dir =
            config_dir().ok_or("Could not find a settings folder to save recent destinations")?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not save recent destinations: {e}"))?;
        let content = self
            .destinations
            .iter()
            .map(|p| p.to_string_lossy())
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(dir.join("destinations.txt"), content)
            .map_err(|e| format!("Could not save recent destinations: {e}"))
    }

    pub(crate) fn quit_now(&mut self, ctx: &egui::Context) {
        self.quit = true;
        let _ = std::fs::remove_dir_all(self.tmp_dir());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub(crate) fn edit(
        &mut self,
        done: String,
        f: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        self.edit_with(done, None, f);
    }

    pub(crate) fn edit_with(
        &mut self,
        done: String,
        pw_after: Option<String>,
        f: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        if let Err(e) = self.begin_edit() {
            return self.fail(e);
        }
        let p = self.path.clone().unwrap();
        self.spawn_job("Updating archive", "Rewriting archive", 0, 0, move || {
            JobOut::Edit(f(&p).map(|_| done), pw_after)
        });
    }

    pub(crate) fn busy(&mut self) -> bool {
        if self.job.is_some() {
            self.fail("Please wait — another operation is still running".into());
            true
        } else {
            false
        }
    }

    pub(crate) fn spawn_job(
        &mut self,
        title: &str,
        detail: &str,
        total: u64,
        files: usize,
        work: impl FnOnce() -> JobOut + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let progress = progress::Control::new(detail, total, files);
        let control = progress.clone();
        std::thread::spawn(move || {
            let out = progress::run(control, work);
            let _ = tx.send(out);
        });
        self.status.clear();
        self.job = Some(Job {
            title: title.to_string(),
            progress,
            background: false,
            rx,
            start: Instant::now(),
        });
    }

    /// One line describing the running operation, for the status bar: (text, fraction, known).
    pub(crate) fn job_line(&self) -> Option<(String, f32, bool)> {
        let j = self.job.as_ref()?;
        let s = j.progress.snapshot();
        let frac = s.fraction();
        let mut text = if j.progress.cancel.is_cancelled() {
            "Cancelling...".into()
        } else {
            j.title.clone()
        };
        if let Some(f) = frac {
            text.push_str(&format!(" · {:.0}%", f * 100.0));
        }
        if let Some(eta) = s.remaining() {
            text.push_str(&format!(" · {} left", fmt_dur(eta.as_secs_f32())));
        }
        Some((text, frac.unwrap_or(0.0), frac.is_some()))
    }

    pub(crate) fn poll_job(&mut self, ctx: &egui::Context) {
        let res = self.job.as_ref().map(|j| j.rx.try_recv());
        match res {
            Some(Ok(out)) => {
                progress::clear_allow_once();
                let cancelled = self
                    .job
                    .take()
                    .is_some_and(|j| j.progress.cancel.is_cancelled());
                if let Some(error) = out
                    .error()
                    .filter(|_| cancelled && !matches!(out, JobOut::Extract(..)))
                {
                    if matches!(out, JobOut::Edit(..)) {
                        self.end_edit(false);
                    }
                    if matches!(out, JobOut::Opened(..)) {
                        self.fail("Opening cancelled — the previous archive is still open".into());
                    } else {
                        self.fail(format!("Cancellation requested: {error}. Completed files were kept; an interrupted file may be incomplete."));
                    }
                } else {
                    self.apply_job(out, ctx);
                }
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.job = None;
                self.fail("The operation stopped unexpectedly".into());
            }
            Some(Err(mpsc::TryRecvError::Empty)) => {
                ctx.request_repaint_after(Duration::from_millis(100))
            }
            None => {}
        }
    }

    pub(crate) fn apply_job(&mut self, out: JobOut, ctx: &egui::Context) {
        match out {
            JobOut::Msg(Ok(m)) => self.ok(m),
            JobOut::Msg(Err(e)) => self.fail(e),
            JobOut::Created(Ok(files)) => {
                self.create = None;
                if let [one] = files.as_slice() {
                    let size = std::fs::metadata(one).map(|m| m.len()).unwrap_or(0);
                    self.open(one.clone());
                    self.ok(format!("Created {} ({})", one.display(), human(size)));
                } else {
                    let dir = files
                        .first()
                        .and_then(|f| f.parent())
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    self.ok(format!("Created {} parts in {dir}", files.len()));
                }
            }
            JobOut::Opened(p, pw, listing) => self.finish_open(p, pw, listing),
            JobOut::Nested(label, r) => match r {
                Ok((file, entries)) => self.push_nested(label, file, entries),
                Err(e) => {
                    if self.pw_err(&e) {
                        self.fail("This archive inside the archive is password-protected — extract it first to open it".into());
                    } else {
                        self.fail(format!("Could not open the archive inside: {e}"));
                    }
                }
            },
            JobOut::Sums(r) => match r {
                Ok(rows) => {
                    self.sums_text = rows;
                    self.sums_msg.clear();
                    self.dialog = Dialog::Checksums;
                    self.ok("Checksums ready".into());
                }
                Err(e) => {
                    if self.pw_err(&e) {
                        self.in1.clear();
                        self.dialog = Dialog::Password(Act::Checksums);
                    } else {
                        self.fail(format!("Checksums failed: {e}"));
                    }
                }
            },
            JobOut::Update(r) => match r {
                Ok(update::Outcome::UpToDate(v)) => {
                    self.update_msg = format!("You have the latest version ({v}).");
                    self.update_url = None;
                }
                Ok(update::Outcome::Newer { version, url }) => {
                    self.update_msg = format!(
                        "Version {version} is available (you have {}).",
                        update::VERSION
                    );
                    self.update_url = Some(url);
                }
                Err(e) => {
                    self.update_msg = if e == update::CURL_MISSING {
                        e.clone()
                    } else {
                        format!("Could not check for updates: {e}")
                    };
                    self.update_url = if e == update::CURL_MISSING {
                        Some(update::RELEASES_URL.to_string())
                    } else {
                        None
                    };
                }
            },
            JobOut::Verified(r) => match r {
                Ok(text) => {
                    self.sums_text.clear();
                    self.sums_msg = text;
                    self.dialog = Dialog::Checksums;
                    self.ok("Verification finished".into());
                }
                Err(e) => self.fail(e),
            },
            JobOut::Batch(items) => {
                self.batch_summary = extraction::summary(&items);
                let bad = items
                    .iter()
                    .any(|i| !matches!(i.outcome, extraction::Outcome::Done { .. }));
                self.dialog = Dialog::BatchSummary;
                if bad {
                    self.fail("Some archives were not extracted — see the summary".into());
                } else {
                    self.ok(format!("Extracted {}", plural(items.len(), "archive")));
                }
            }
            JobOut::Updated(archive, pw, r) => match r {
                Ok(m) => {
                    if self.source.as_ref() == Some(&archive) {
                        self.open_pw(archive, pw);
                    }
                    self.ok(m);
                }
                Err(e) => self.fail(format!("Could not update the archive: {e}")),
            },
            JobOut::Created(Err(e)) => self.fail(format!("Could not create the archive: {e}")),
            JobOut::Extract(r, selected_only, open_folder) => match r {
                Ok(report) => {
                    self.last_destination = Some(report.destination.clone());
                    let message = format!(
                        "{} saved, {} skipped. Destination: {}",
                        plural(report.written, "file"),
                        report.skipped,
                        report.destination.display()
                    );
                    let saved = self.remember_destination(&report.destination);
                    let opened = if open_folder {
                        launch_folder(&report.destination)
                    } else {
                        Ok(())
                    };
                    match (saved, opened) {
                        (Ok(()), Ok(())) => self.ok(message),
                        (saved, opened) => {
                            let mut details = vec![message];
                            if let Err(e) = saved {
                                details.push(e);
                            }
                            if let Err(e) = opened {
                                details.push(format!("Could not open destination: {e}"));
                            }
                            self.fail(details.join(". "));
                        }
                    }
                }
                Err(e) => {
                    if self.pw_err(&e) {
                        self.in1.clear();
                        self.dialog = Dialog::Password(Act::Extract(selected_only));
                    } else {
                        if e.contains(progress::LIMIT_MARK) {
                            return self.limit_prompt(e);
                        }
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
                        if e.contains(progress::LIMIT_MARK) {
                            return self.limit_prompt(e);
                        }
                        self.fail(format!("Preview failed: {e}"));
                    }
                }
            },
            JobOut::PreviewImage(r) => match r {
                Ok((name, w, h, rgba, note, pdf)) => {
                    self.show_preview_image(ctx, name, w, h, rgba, note);
                    self.preview_pdf = pdf;
                }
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
                    Ok(()) => {
                        self.watch_opened(&path);
                        self.ok(format!(
                            "Opened {} in your default app",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ));
                    }
                    Err(e) => self.fail(format!("Could not open the file: {e}")),
                },
                Err(e) => {
                    if self.pw_err(&e) {
                        self.in1.clear();
                        self.dialog = Dialog::Password(Act::OpenFile);
                    } else {
                        if e.contains(progress::LIMIT_MARK) {
                            return self.limit_prompt(e);
                        }
                        self.fail(format!("Could not extract the file to open it: {e}"));
                    }
                }
            },
        }
    }

    pub(crate) fn progress_window(job: &mut Option<Job>, ctx: &egui::Context) {
        let Some(j) = job else { return };
        if j.background {
            return;
        }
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
}
