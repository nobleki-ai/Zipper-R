//! Changing archives: add, delete, rename, save, undo, live editing of opened files.

use crate::*;

impl App {
    /// The "Add" button: ask whether to add files or a folder, then add them to the open archive
    /// (or start a new one when nothing is open).
    pub(crate) fn add(&mut self) {
        self.add_folder = false;
        self.dialog = Dialog::AddChoice;
    }

    pub(crate) fn pick_and_add(&mut self, folders: bool) {
        let picked = if folders {
            rfd::FileDialog::new()
                .set_title("Add folders")
                .pick_folders()
        } else {
            rfd::FileDialog::new().set_title("Add files").pick_files()
        };
        if let Some(paths) = picked {
            self.add_paths(paths);
        }
    }

    pub(crate) fn default_folder(paths: &[PathBuf]) -> PathBuf {
        paths
            .first()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| home("Documents"))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub(crate) fn new_archive(&mut self, paths: Vec<PathBuf>) {
        if let Some(c) = &mut self.create {
            c.add_paths(paths);
        } else {
            self.create = Some(create::CreateDialog::new(
                Self::default_folder(&paths),
                paths,
            ));
        }
    }

    pub(crate) fn add_paths(&mut self, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        if self.path.is_none() {
            return self.new_archive(files);
        }
        let prefix = if self.cwd.is_empty() {
            String::new()
        } else {
            format!("{}/", self.cwd.join("/"))
        };
        let level = self.level();
        let n = files.len();
        let pw = self.pw();
        self.edit(
            format!("Added {} — Save to keep the change", plural(n, "item")),
            move |p| archive::add_files(p, &files, &prefix, level, &pw),
        );
    }

    pub(crate) fn start_create(&mut self, spec: archive::CreateSpec, srcs: Vec<archive::Src>) {
        if self.busy() {
            return;
        }
        let (files, _, total) = archive::summarize(&srcs);
        let name = spec
            .dest
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.spawn_job("Creating archive", &name, total, files, move || {
            JobOut::Created(archive::create(&spec, &srcs))
        });
    }

    pub(crate) fn handle_drop(&mut self, files: Vec<PathBuf>) {
        let is_archive = |p: &PathBuf| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            p.is_file()
                && [
                    ".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz",
                    ".zst", ".lz4", ".cab", ".iso", ".jar", ".cbz", ".cbr", ".epub", ".apk",
                    ".whl", ".wim", ".arj", ".lzh", ".lha", ".sit", ".cpio", ".rpm", ".deb",
                    ".udeb", ".a", ".ar",
                ]
                .iter()
                .any(|e| n.ends_with(e))
        };
        if self.create.is_some() {
            return self.new_archive(files);
        }
        if files.len() > 1 && self.create.is_none() && files.iter().all(&is_archive) {
            return self.start_batch_dialog(files);
        }
        let open_it = (files.len() == 1 && is_archive(&files[0]))
            || (self.path.is_none() && files.iter().all(|f| f.is_file() && is_archive(f)));
        if open_it {
            self.open(files[0].clone());
        } else {
            self.add_paths(files);
        }
    }

    pub(crate) fn delete(&mut self) {
        let sel: Vec<String> = self.selected.iter().cloned().collect();
        let pw = self.pw();
        let n = sel.len();
        self.edit(
            format!("Deleted {} — Save to keep the change", plural(n, "item")),
            move |p| archive::delete_entries(p, &sel, &pw),
        );
    }

    pub(crate) fn encrypt(&mut self, pw: &str) {
        let newpw = pw.to_string();
        let old = self.pw();
        let level = self.level();
        let np = newpw.clone();
        self.edit_with(
            "Archive encrypted — Save to keep the change".into(),
            Some(newpw),
            move |p| archive::encrypt_zip(p, &np, level, &old),
        );
    }
    pub(crate) fn undo_redo(&mut self, undo: bool) {
        if self.busy() {
            return;
        }
        let popped = if undo {
            self.undo.pop()
        } else {
            self.redo.pop()
        };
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
        if undo {
            self.redo.push(other)
        } else {
            self.undo.push(other)
        }
        self.refresh();
        self.ok(if undo {
            "Undone".into()
        } else {
            "Redone".into()
        });
    }

    pub(crate) fn save(&mut self) {
        if self.busy() {
            return;
        }
        let (Some(src), Some(cur)) = (self.source.clone(), self.path.clone()) else {
            return;
        };
        if !self.dirty() {
            return self.ok("No changes to save".into());
        }
        match archive::save_over(&cur, &src) {
            Ok(()) => {
                self.saved_depth = self.undo.len();
                self.ok("Saved".into());
            }
            Err(e) => self.fail(format!("Save failed: {e}")),
        }
    }

    pub(crate) fn do_save_as(&mut self) {
        if self.busy() {
            return;
        }
        let Some(cur) = self.path.clone() else { return };
        let mut fmt = archive::OutFmt::ALL[self.fmt_idx.min(archive::OutFmt::ALL.len() - 1)];
        if fmt == archive::OutFmt::Rar && !self.rar_enabled {
            fmt = archive::OutFmt::Zip;
        }
        let name = self
            .source
            .as_ref()
            .and_then(|s| s.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or("archive".into());
        let stem = name.split('.').next().unwrap_or("archive").to_string();
        let last = fmt.ext().rsplit('.').next().unwrap_or("zip");
        let Some(mut dest) = rfd::FileDialog::new()
            .set_title("Save as")
            .set_file_name(format!("{stem}.{}", fmt.ext()))
            .add_filter(fmt.label(), &[last])
            .save_file()
        else {
            return;
        };
        if !dest.to_string_lossy().to_lowercase().ends_with(fmt.ext()) {
            dest = PathBuf::from(format!("{}.{}", dest.display(), fmt.ext()));
        }
        let pw = self.pw();
        let label = fmt.label();
        let d2 = dest.clone();
        let fname = dest
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.spawn_job(
            &format!("Converting to {label}"),
            &fname,
            self.entries.iter().map(|e| e.size).sum(),
            self.entries.iter().filter(|e| !e.is_dir).count(),
            move || {
                JobOut::Msg(
                    archive::convert(&cur, &pw, &d2, fmt)
                        .map(|_| format!("Saved a {label} copy: {}", d2.display()))
                        .map_err(|e| format!("Save as failed: {e}")),
                )
            },
        );
    }

    pub(crate) fn split(&mut self, mb: u64) {
        if self.busy() {
            return;
        }
        let Some(p) = self.source.clone() else { return };
        self.spawn_job(
            "Splitting archive",
            "Writing numbered parts",
            0,
            0,
            move || {
                JobOut::Msg(
                    archive::split(&p, mb)
                        .map(|n| format!("Split into {} next to the original", plural(n, "part"))),
                )
            },
        );
    }
    /// Starts watching a file that was just opened from the archive for changes made by its app.
    pub(crate) fn watch_opened(&mut self, file: &Path) {
        let Some((archive, entry, password)) = self.open_map.get(file).cloned() else {
            return;
        };
        let Ok(meta) = std::fs::metadata(file) else {
            return;
        };
        let stamp = (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len());
        self.watches.retain(|w| w.file != file);
        self.watches.push(Watch {
            file: file.to_path_buf(),
            entry,
            archive,
            password,
            seen: stamp,
            last: stamp,
        });
    }

    /// Once a second: has an app saved a change to one of the files opened from an archive?
    /// A change counts when it has stayed the same for a second, so half-written files are skipped.
    pub(crate) fn check_watches(&mut self) {
        if self.watches.is_empty() || self.last_watch_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_watch_check = Instant::now();
        if self.dialog != Dialog::None || self.job.is_some() || self.update_idx.is_some() {
            return;
        }
        for i in 0..self.watches.len() {
            let w = &mut self.watches[i];
            let Ok(meta) = std::fs::metadata(&w.file) else {
                continue;
            };
            let now = (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len());
            if now == w.seen {
                continue;
            }
            if now == w.last && std::fs::File::open(&w.file).is_ok() {
                self.update_idx = Some(i);
                self.dialog = Dialog::UpdateArchive;
                return;
            }
            w.last = now;
        }
    }

    /// Answer to "file.docx was changed - update the archive?".
    pub(crate) fn update_archive_from_watch(&mut self, yes: bool) {
        let Some(i) = self.update_idx.take() else {
            return;
        };
        let Some(w) = self.watches.get_mut(i) else {
            return;
        };
        w.seen = w.last;
        if !yes {
            return;
        }
        let (file, entry, archive, password) = (
            w.file.clone(),
            w.entry.clone(),
            w.archive.clone(),
            w.password.clone(),
        );
        if self.source.as_ref() == Some(&archive) && self.dirty() {
            return self.fail("Save or undo your other changes first, then open the file again to update the archive".into());
        }
        if self.busy() {
            return;
        }
        let level = self.level();
        let name = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.spawn_job("Updating archive", &name, 0, 0, move || {
            let r = archive::replace_entry(&archive, &entry, &file, level, &password);
            JobOut::Updated(
                archive,
                password,
                r.map(|_| format!("Updated {entry} in the archive")),
            )
        });
    }
}
