//! Right-click actions, Windows integration, batch work, checksums and saved passwords.

use crate::*;

impl App {
    /// The small window used for right-click actions: progress, then close by itself.
    pub(crate) fn cli_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll_job(&ctx);
        let Some(cli) = &self.cli else { return };
        let (verb, paths, started) = (cli.verb, cli.paths.clone(), cli.started);
        if !started && self.frames >= 3 && self.job.is_none() {
            let pw = cli.password.clone();
            let label = if paths.len() == 1 {
                paths[0]
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            } else {
                format!("{} items", paths.len())
            };
            if let Some(c) = &mut self.cli {
                c.started = true;
            }
            self.status.clear();
            self.error = false;
            self.spawn_job(verb.title(), &label, 0, 0, move || {
                JobOut::Msg(shell::run(verb, &paths, &pw))
            });
        } else if started && self.job.is_none() && !self.error && !self.status.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let mut retry = false;
        let mut close = false;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .inner_margin(egui::Margin::same(20)),
            )
            .show_inside(ui, |ui| {
                ui.label(
                    RichText::new(format!("{} — Zipper-R", verb.title()))
                        .size(18.0)
                        .strong()
                        .color(ink()),
                );
                ui.add_space(6.0);
                if self.error {
                    ui.label(
                        RichText::new(self.status.clone()).color(Color32::from_rgb(220, 38, 38)),
                    );
                    ui.add_space(10.0);
                    let needs_pw = self.status.to_lowercase().contains("password");
                    if needs_pw && let Some(c) = &mut self.cli {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.password)
                                .password(true)
                                .hint_text("Password"),
                        );
                    }
                    ui.horizontal(|ui| {
                        if needs_pw && ui.button("Try again").clicked() {
                            retry = true;
                        }
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                } else if self.job.is_none() {
                    ui.label(RichText::new(self.status.clone()).color(muted()));
                }
            });
        if retry && let Some(c) = &mut self.cli {
            c.started = false;
        }
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        Self::progress_window(&mut self.job, &ctx);
    }

    /// Reads which Windows integrations are currently registered (does nothing elsewhere).
    pub(crate) fn shell_refresh(&mut self) {
        self.saved_list = self.vault.list();
        #[cfg(windows)]
        {
            let st = shell::status(shell::CLASSES);
            self.shell_menu = st.menu;
            self.shell_assoc = st.assoc;
        }
    }

    #[cfg(windows)]
    pub(crate) fn set_shell(&mut self, menu: bool, on: bool) {
        let result = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| match (menu, on) {
                (true, true) => shell::install_menu(shell::CLASSES, &exe),
                (true, false) => {
                    shell::remove_menu(shell::CLASSES);
                    Ok(())
                }
                (false, true) => shell::install_assoc(shell::CLASSES, &exe),
                (false, false) => {
                    shell::remove_assoc(shell::CLASSES);
                    Ok(())
                }
            });
        shell::notify_changed();
        self.shell_refresh();
        match result {
            Ok(()) => self.ok(if on {
                "Added — it works right away in File Explorer".into()
            } else {
                "Removed".into()
            }),
            Err(e) => self.fail(format!("Could not change the registry: {e}")),
        }
    }

    // ---- several archives at once ---------------------------------------------------------

    pub(crate) fn start_batch_dialog(&mut self, files: Vec<PathBuf>) {
        self.batch_files = files;
        self.batch_dest = None;
        self.dialog = Dialog::Batch;
    }

    pub(crate) fn run_batch(&mut self) {
        if self.busy() {
            return;
        }
        let files = std::mem::take(&mut self.batch_files);
        let (dest, smart) = (self.batch_dest.clone(), self.extract_smart);
        let passwords = if self.save_pw {
            self.vault.passwords()
        } else {
            vec![]
        };
        let n = files.len();
        self.spawn_job(
            "Extracting archives",
            &format!("{n} archives"),
            0,
            n,
            move || {
                JobOut::Batch(extraction::batch(
                    &files,
                    dest.as_deref(),
                    smart,
                    &passwords,
                ))
            },
        );
    }

    // ---- checksums ------------------------------------------------------------------------

    /// Files the person selected, including everything inside selected folders.
    pub(crate) fn selected_files(&self) -> Vec<Entry> {
        let sel: Vec<String> = self.selected.iter().cloned().collect();
        self.entries
            .iter()
            .filter(|e| !e.is_dir && archive::matches(&e.path, &sel))
            .cloned()
            .collect()
    }

    pub(crate) fn checksums(&mut self) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        let files = self.selected_files();
        if files.is_empty() {
            return self.fail("Select one or more files first".into());
        }
        if self.needs_password() {
            self.in1.clear();
            self.dialog = Dialog::Password(Act::Checksums);
            return;
        }
        let pw = self.pw();
        let total: u64 = files.iter().map(|e| e.size).sum();
        let n = files.len();
        self.spawn_job(
            "Calculating checksums",
            &format!("{n} file(s)"),
            total,
            n,
            move || {
                let mut out = vec![];
                for e in files {
                    progress::start_file(&e.path, e.size);
                    match archive::checksums(&p, &e.path, &pw) {
                        Ok(s) => out.push((e.path.clone(), s)),
                        Err(err) => return JobOut::Sums(Err(format!("{}: {err}", e.path))),
                    }
                    progress::finish_file();
                }
                JobOut::Sums(Ok(out))
            },
        );
    }

    pub(crate) fn verify_checksum_file(&mut self) {
        if self.busy() {
            return;
        }
        let Some(p) = self.path.clone() else { return };
        let Some(file) = rfd::FileDialog::new()
            .set_title("Checksum file")
            .add_filter(
                "Checksum files",
                &[
                    "sha256",
                    "sha256sum",
                    "md5",
                    "md5sum",
                    "crc32",
                    "sfv",
                    "txt",
                ],
            )
            .add_filter("All files", &["*"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read(&file) {
            Ok(b) => String::from_utf8_lossy(&b).to_string(),
            Err(e) => return self.fail(format!("Could not read the checksum file: {e}")),
        };
        let lines = archive::parse_checksum_file(&text);
        if lines.is_empty() {
            return self.fail(
                "That file has no checksums in a format this app knows (hash  filename)".into(),
            );
        }
        if self.needs_password() {
            return self.fail("Enter the archive's password first".into());
        }
        let only: Vec<String> = self.selected_files().into_iter().map(|e| e.path).collect();
        let (entries, pw) = (self.entries.clone(), self.pw());
        let n = lines.len();
        self.spawn_job(
            "Verifying checksums",
            &format!("{n} line(s)"),
            0,
            n,
            move || {
                JobOut::Verified(Ok(archive::verify_report(&archive::verify_lines(
                    &p, &entries, &pw, &lines, &only,
                ))))
            },
        );
    }

    // ---- saved passwords ------------------------------------------------------------------

    /// "Try saved passwords" in the password window: the first one that opens the archive is used.
    pub(crate) fn try_saved_passwords(&mut self, act: Act, ctx: &egui::Context) {
        let target = if act == Act::Open {
            self.pending_open.clone()
        } else {
            self.path.clone()
        };
        let Some(p) = target else { return };
        let list = self.vault.passwords();
        if list.is_empty() {
            return self.fail(
                "No passwords are saved. Turn on \"Save passwords\" in Settings first".into(),
            );
        }
        let found = list.into_iter().find(|pw| match archive::list(&p, pw) {
            Ok(mut v) => {
                v.retain(|e| !e.path.is_empty() && e.path != ".");
                archive::check_password(&p, &v, pw)
            }
            Err(_) => false,
        });
        match found {
            Some(pw) => {
                self.in1 = pw;
                self.submit_password(act, ctx);
            }
            None => {
                self.dialog = Dialog::Password(act);
                self.fail("None of the saved passwords opens this archive".into());
            }
        }
    }

    /// Whether the password window should offer "Try saved passwords".
    pub(crate) fn vault_has_items(&self) -> bool {
        self.save_pw || !self.saved_list.is_empty()
    }

    pub(crate) fn remove_leftovers(&mut self) {
        let files = std::mem::take(&mut self.leftovers);
        match archive::remove_leftovers(&files) {
            Ok(n) => self.ok(format!("Removed {n} leftover temporary file(s)")),
            Err(e) => self.fail(e),
        }
    }

    /// An extraction or preview was stopped by a safety limit: explain and offer "Allow once".
    pub(crate) fn limit_prompt(&mut self, message: String) {
        self.limit_msg = message;
        self.dialog = Dialog::LimitHit;
    }

    pub(crate) fn create_dialog(&mut self, ctx: &egui::Context) {
        if self.create.is_none() || self.job.is_some() {
            return;
        }
        let rar = self.rar_enabled;
        let action = match &mut self.create {
            Some(c) => c.ui(ctx, rar, muted()),
            None => return,
        };
        match action {
            create::Action::None => {}
            create::Action::Cancel => self.create = None,
            create::Action::AddFiles => {
                if let Some(p) = rfd::FileDialog::new().set_title("Add files").pick_files() {
                    self.new_archive(p);
                }
            }
            create::Action::AddFolder => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("Add folders")
                    .pick_folders()
                {
                    self.new_archive(p);
                }
            }
            create::Action::Start(spec, srcs) => self.start_create(*spec, srcs),
        }
    }

    pub(crate) fn rows(&self) -> Vec<Row> {
        let q = self.filter.to_lowercase();
        let prefix = if self.cwd.is_empty() {
            String::new()
        } else {
            format!("{}/", self.cwd.join("/"))
        };
        let mut dirs: BTreeSet<String> = BTreeSet::new();
        let mut files: Vec<Row> = vec![];
        let mut dir_meta: std::collections::HashMap<String, String> = Default::default();
        for e in &self.entries {
            let mk = |name: String| Row {
                name,
                full: e.path.clone(),
                is_dir: e.is_dir,
                size: e.size,
                packed: e.packed,
                modified: e.modified.clone(),
                crc: e.crc,
                enc: e.encrypted,
            };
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
            let Some(rest) = e.path.strip_prefix(&prefix) else {
                continue;
            };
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

    pub(crate) fn folders(&self) -> Vec<String> {
        let mut s = BTreeSet::new();
        for e in &self.entries {
            let parts: Vec<&str> = e.path.split('/').collect();
            let n = if e.is_dir {
                parts.len()
            } else {
                parts.len() - 1
            };
            for i in 1..=n {
                s.insert(parts[..i].join("/"));
            }
        }
        s.into_iter().collect()
    }
}
