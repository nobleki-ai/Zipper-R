//! The "Create archive" dialog: choose what goes in, the format and its options.

use crate::archive::{self, CreateSpec, Level, Method, OutFmt, Src};
use eframe::egui::{self, Align2, RichText};
use std::path::PathBuf;
use std::sync::mpsc;

pub enum Action {
    None,
    Cancel,
    AddFiles,
    AddFolder,
    Start(Box<CreateSpec>, Vec<Src>),
}

pub struct CreateDialog {
    pub name: String,
    pub folder: PathBuf,
    pub fmt: OutFmt,
    pub level: Level,
    pub method: Method,
    pub solid: bool,
    pub split: usize, // 0 none, 1 = 100 MB, 2 = 700 MB, 3 = 4 GB, 4 = custom
    pub split_custom: String,
    pub password: String,
    pub password2: String,
    pub encrypt_names: bool,
    pub comment: String,
    pub delete_after: bool,
    pub paths: Vec<PathBuf>,
    pub srcs: Vec<Src>,
    pub scan_error: Option<String>,
    scan: Option<mpsc::Receiver<Result<Vec<Src>, String>>>,
    pub error: Option<String>,
}

const SPLITS: [(&str, u64); 3] = [("100 MB", 100), ("700 MB", 700), ("4 GB", 4096)];

impl CreateDialog {
    pub fn new(folder: PathBuf, paths: Vec<PathBuf>) -> Self {
        let name = match paths.as_slice() {
            [one] => one
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            [first, ..] => first
                .parent()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            [] => String::new(),
        };
        let mut d = Self {
            name: if name.is_empty() {
                "Archive".into()
            } else {
                name
            },
            folder,
            fmt: OutFmt::Zip,
            level: Level::Normal,
            method: Method::Default,
            solid: true,
            split: 0,
            split_custom: "50".into(),
            password: String::new(),
            password2: String::new(),
            encrypt_names: false,
            comment: String::new(),
            delete_after: false,
            paths: vec![],
            srcs: vec![],
            scan_error: None,
            scan: None,
            error: None,
        };
        d.add_paths(paths);
        d
    }

    pub fn add_paths(&mut self, more: Vec<PathBuf>) {
        for p in more {
            if !self.paths.contains(&p) {
                self.paths.push(p);
            }
        }
        self.rescan();
    }

    fn rescan(&mut self) {
        let paths = self.paths.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(archive::expand_sources(&paths));
        });
        self.scan = Some(rx);
    }

    pub fn formats(rar_enabled: bool) -> Vec<OutFmt> {
        let mut v = vec![
            OutFmt::Zip,
            OutFmt::SevenZ,
            OutFmt::TarGz,
            OutFmt::TarXz,
            OutFmt::TarZst,
        ];
        if rar_enabled {
            v.push(OutFmt::Rar);
        }
        v
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.scan
            && let Ok(r) = rx.try_recv()
        {
            self.scan = None;
            match r {
                Ok(v) => {
                    self.srcs = v;
                    self.scan_error = None;
                }
                Err(e) => {
                    self.srcs.clear();
                    self.scan_error = Some(e);
                }
            }
        }
    }

    fn split_mb(&self) -> Option<u64> {
        match self.split {
            1..=3 => Some(SPLITS[self.split - 1].1),
            4 => self
                .split_custom
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|m| *m > 0),
            _ => None,
        }
    }

    pub fn spec(&self) -> Result<CreateSpec, String> {
        let name = self.name.trim();
        if name.is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return Err("Enter an archive name without \\ / : * ? \" < > |".into());
        }
        if !self.folder.is_dir() && self.folder.exists() {
            return Err("The destination is not a folder".into());
        }
        if self.split == 4 && self.split_mb().is_none() {
            return Err("Enter the part size in MB as a number".into());
        }
        if !self.password.is_empty() {
            if !archive::supports_password(self.fmt) {
                return Err(format!(
                    "{} can't be password-protected — pick ZIP, 7Z or RAR",
                    self.fmt.label()
                ));
            }
            if self.password != self.password2 {
                return Err("The two passwords don't match".into());
            }
        }
        let lower = name.to_lowercase();
        let file = if lower.ends_with(&format!(".{}", self.fmt.ext())) {
            name.to_string()
        } else {
            format!("{name}.{}", self.fmt.ext())
        };
        let mut spec = CreateSpec::new(self.folder.join(file), self.fmt);
        spec.level = self.level;
        spec.method = if archive::methods_for(self.fmt).contains(&self.method) {
            self.method
        } else {
            Method::Default
        };
        spec.solid = self.solid;
        spec.split_mb = self.split_mb();
        spec.password = self.password.clone();
        spec.encrypt_names = self.encrypt_names;
        spec.comment = if self.fmt == OutFmt::Zip {
            self.comment.clone()
        } else {
            String::new()
        };
        spec.delete_after = self.delete_after && !self.srcs.is_empty();
        Ok(spec)
    }

    pub fn ui(&mut self, ctx: &egui::Context, rar_enabled: bool, muted: egui::Color32) -> Action {
        self.poll();
        if self.scan.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut action = Action::None;
        let formats = Self::formats(rar_enabled);
        if !formats.contains(&self.fmt) {
            self.fmt = OutFmt::Zip;
        }
        egui::Window::new("Create archive").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_width(470.0);
            // ---- what goes in
            ui.label(RichText::new("CONTENTS").size(11.0).strong().color(muted));
            ui.horizontal(|ui| {
                if ui.button("Add files…").clicked() {
                    action = Action::AddFiles;
                }
                if ui.button("Add folder…").clicked() {
                    action = Action::AddFolder;
                }
                if !self.paths.is_empty() && ui.button("Clear").clicked() {
                    self.paths.clear();
                    self.rescan();
                }
            });
            if let Some(e) = &self.scan_error {
                ui.colored_label(egui::Color32::from_rgb(220, 38, 38), e);
            } else if self.scan.is_some() {
                ui.label(RichText::new("Counting files…").color(muted));
            } else if self.paths.is_empty() {
                ui.label(RichText::new("Nothing added yet — this will create an empty archive. You can also drop files or folders here.").color(muted));
            } else {
                let (files, dirs, bytes) = archive::summarize(&self.srcs);
                ui.label(format!("{}, {} · {}", crate::util::plural(files, "file"), crate::util::plural(dirs, "folder"), crate::human(bytes)));
                ui.label(RichText::new(format!("Estimated archive size: about {}", crate::human(archive::estimate_size(&self.srcs, self.fmt, self.level)))).color(muted));
            }
            ui.add_space(6.0);
            // ---- where
            ui.label(RichText::new("NAME AND FOLDER").size(11.0).strong().color(muted));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(250.0).hint_text("Archive name"));
                ui.label(RichText::new(format!(".{}", self.fmt.ext())).color(muted));
            });
            ui.horizontal(|ui| {
                let mut f = self.folder.to_string_lossy().to_string();
                if ui.add(egui::TextEdit::singleline(&mut f).desired_width(340.0)).changed() {
                    self.folder = PathBuf::from(f);
                }
                if ui.button("Browse…").clicked()
                    && let Some(d) = rfd::FileDialog::new().set_directory(&self.folder).pick_folder() {
                        self.folder = d;
                    }
            });
            ui.add_space(6.0);
            // ---- format & level
            ui.label(RichText::new("FORMAT AND COMPRESSION").size(11.0).strong().color(muted));
            egui::Grid::new("create_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Format");
                egui::ComboBox::from_id_salt("create_fmt").selected_text(self.fmt.label()).show_ui(ui, |ui| {
                    for f in &formats {
                        ui.selectable_value(&mut self.fmt, *f, f.label());
                    }
                });
                ui.end_row();
                ui.label("Level");
                egui::ComboBox::from_id_salt("create_level").selected_text(self.level.label()).show_ui(ui, |ui| {
                    for l in Level::ALL {
                        ui.selectable_value(&mut self.level, l, l.label());
                    }
                });
                ui.end_row();
                let methods = archive::methods_for(self.fmt);
                if !methods.is_empty() {
                    if !methods.contains(&self.method) {
                        self.method = methods[0];
                    }
                    ui.label("Method");
                    ui.add_enabled_ui(self.level != Level::Store, |ui| {
                        egui::ComboBox::from_id_salt("create_method").selected_text(self.method.label()).show_ui(ui, |ui| {
                            for m in methods {
                                ui.selectable_value(&mut self.method, *m, m.label());
                            }
                        });
                    });
                    ui.end_row();
                }
            });
            ui.label(RichText::new("Tip: ZIP opens everywhere; 7z makes the smallest files.").size(11.5).color(muted));
            if self.fmt == OutFmt::SevenZ {
                ui.checkbox(&mut self.solid, "Solid archive (smaller, but opening one file reads the others)");
            }
            ui.add_space(6.0);
            // ---- split
            ui.label(RichText::new("SPLIT INTO PARTS").size(11.0).strong().color(muted));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.split, 0, "No split");
                for (i, (l, _)) in SPLITS.iter().enumerate() {
                    ui.selectable_value(&mut self.split, i + 1, *l);
                }
                ui.selectable_value(&mut self.split, 4, "Custom");
                if self.split == 4 {
                    ui.add(egui::TextEdit::singleline(&mut self.split_custom).desired_width(50.0));
                    ui.label("MB");
                }
            });
            ui.add_space(6.0);
            // ---- password
            ui.label(RichText::new("PASSWORD").size(11.0).strong().color(muted));
            let can_pw = archive::supports_password(self.fmt);
            ui.add_enabled_ui(can_pw, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.password).password(true).desired_width(210.0).hint_text("Password (optional)"));
                    ui.add(egui::TextEdit::singleline(&mut self.password2).password(true).desired_width(210.0).hint_text("Repeat password"));
                });
                if matches!(self.fmt, OutFmt::SevenZ | OutFmt::Rar) {
                    ui.checkbox(&mut self.encrypt_names, "Encrypt file names");
                }
            });
            ui.label(RichText::new(match self.fmt {
                OutFmt::Zip => "ZIP uses AES-256 encryption.",
                OutFmt::SevenZ => "7Z uses AES-256 encryption.",
                OutFmt::Rar => "RAR uses AES-256 encryption.",
                _ => "This format can't be password-protected.",
            }).size(11.5).color(muted));
            if self.fmt == OutFmt::Zip {
                ui.add_space(4.0);
                ui.label("Archive comment");
                ui.add(egui::TextEdit::multiline(&mut self.comment).desired_rows(2).desired_width(f32::INFINITY));
            }
            ui.add_space(6.0);
            ui.checkbox(&mut self.delete_after, "Delete files after compressing");
            if self.delete_after {
                ui.colored_label(egui::Color32::from_rgb(220, 38, 38), "The original files and folders are removed once the archive is complete.");
            }
            if let Some(e) = &self.error {
                ui.add_space(4.0);
                ui.colored_label(egui::Color32::from_rgb(220, 38, 38), e);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let busy = self.scan.is_some();
                if ui.add_enabled(!busy, egui::Button::new("Create")).clicked() {
                    match self.spec() {
                        Ok(spec) => {
                            self.error = None;
                            action = Action::Start(Box::new(spec), self.srcs.clone());
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                if ui.button("Cancel").clicked() {
                    action = Action::Cancel;
                }
            });
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::{CreateSpec, create, expand_sources, extract, list};

    fn tree() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("proj");
        std::fs::create_dir_all(root.join("sub/deeper")).unwrap();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::write(root.join("a.txt"), "hello world ".repeat(500)).unwrap();
        std::fs::write(root.join("sub/b.txt"), "second file").unwrap();
        std::fs::write(root.join("sub/deeper/c.bin"), vec![7u8; 20_000]).unwrap();
        (d, root)
    }

    fn check(fmt: OutFmt, pw: &str) {
        let (d, root) = tree();
        let srcs = expand_sources(std::slice::from_ref(&root)).unwrap();
        assert!(
            srcs.iter().any(|s| s.rel == "proj/empty" && s.is_dir),
            "empty folder listed"
        );
        let dest = d.path().join(format!("out.{}", fmt.ext()));
        let mut spec = CreateSpec::new(dest.clone(), fmt);
        spec.password = pw.to_string();
        let written = create(&spec, &srcs).unwrap_or_else(|e| panic!("{}: {e}", fmt.label()));
        assert_eq!(written, vec![dest.clone()]);
        let entries = list(&dest, pw).unwrap_or_else(|e| panic!("list {}: {e}", fmt.label()));
        let names: Vec<String> = entries
            .iter()
            .map(|e| e.path.trim_end_matches('/').to_string())
            .collect();
        for want in ["proj/a.txt", "proj/sub/b.txt", "proj/sub/deeper/c.bin"] {
            assert!(
                names.iter().any(|n| n == want),
                "{} missing {want}: {names:?}",
                fmt.label()
            );
        }
        let out = d.path().join("extracted");
        extract(&dest, &out, &[], pw).unwrap_or_else(|e| panic!("extract {}: {e}", fmt.label()));
        assert_eq!(
            std::fs::read(out.join("proj/sub/deeper/c.bin")).unwrap(),
            vec![7u8; 20_000]
        );
        assert_eq!(
            std::fs::read_to_string(out.join("proj/sub/b.txt")).unwrap(),
            "second file"
        );
        assert!(
            out.join("proj/empty").is_dir(),
            "{} keeps empty folders",
            fmt.label()
        );
    }

    #[test]
    fn zip_with_folders() {
        check(OutFmt::Zip, "");
    }
    #[test]
    fn zip_with_folders_and_password() {
        check(OutFmt::Zip, "s3cret");
    }
    #[test]
    fn sevenz_with_folders() {
        check(OutFmt::SevenZ, "");
    }
    #[test]
    fn sevenz_with_folders_and_password() {
        check(OutFmt::SevenZ, "s3cret");
    }
    #[test]
    fn rar_with_folders() {
        check(OutFmt::Rar, "");
    }
    #[test]
    fn rar_with_folders_and_password() {
        check(OutFmt::Rar, "s3cret");
    }
    #[test]
    fn tar_gz_with_folders() {
        check(OutFmt::TarGz, "");
    }
    #[test]
    fn tar_xz_with_folders() {
        check(OutFmt::TarXz, "");
    }
    #[test]
    fn tar_zst_with_folders() {
        check(OutFmt::TarZst, "");
    }

    #[test]
    fn tar_formats_refuse_a_password() {
        let (d, root) = tree();
        let srcs = expand_sources(&[root]).unwrap();
        let mut spec = CreateSpec::new(d.path().join("x.tar.gz"), OutFmt::TarGz);
        spec.password = "pw".into();
        assert!(create(&spec, &srcs).is_err());
        assert!(!d.path().join("x.tar.gz").exists());
    }

    #[test]
    fn zip_wrong_password_is_rejected_and_comment_is_kept() {
        let (d, root) = tree();
        let srcs = expand_sources(&[root]).unwrap();
        let dest = d.path().join("c.zip");
        let mut spec = CreateSpec::new(dest.clone(), OutFmt::Zip);
        spec.password = "right".into();
        spec.comment = "my note".into();
        create(&spec, &srcs).unwrap();
        assert!(extract(&dest, &d.path().join("bad"), &[], "wrong").is_err());
        let z = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
        assert_eq!(z.comment(), b"my note");
    }

    #[test]
    fn sevenz_encrypted_names_and_non_solid() {
        let (d, root) = tree();
        let srcs = expand_sources(&[root]).unwrap();
        let dest = d.path().join("n.7z");
        let mut spec = CreateSpec::new(dest.clone(), OutFmt::SevenZ);
        spec.password = "pw".into();
        spec.encrypt_names = true;
        spec.solid = false;
        spec.level = Level::Fastest;
        create(&spec, &srcs).unwrap();
        assert!(
            list(&dest, "").is_err(),
            "names are hidden without the password"
        );
        assert!(list(&dest, "pw").unwrap().len() >= 4);
    }

    #[test]
    fn split_makes_parts_and_removes_the_whole_file() {
        let (d, root) = tree();
        std::fs::write(
            root.join("big.bin"),
            (0..2_500_000u32)
                .flat_map(|i| i.wrapping_mul(2654435761).to_le_bytes())
                .collect::<Vec<u8>>(),
        )
        .unwrap();
        let srcs = expand_sources(&[root]).unwrap();
        let dest = d.path().join("s.zip");
        let mut spec = CreateSpec::new(dest.clone(), OutFmt::Zip);
        spec.level = Level::Store;
        spec.split_mb = Some(4);
        let parts = create(&spec, &srcs).unwrap();
        assert!(parts.len() >= 2, "{parts:?}");
        assert!(!dest.exists());
        assert!(parts.iter().all(|p| p.exists()));
    }

    #[test]
    fn delete_after_removes_sources_only_on_success() {
        let (d, root) = tree();
        let srcs = expand_sources(std::slice::from_ref(&root)).unwrap();
        let mut spec = CreateSpec::new(d.path().join("k.zip"), OutFmt::Zip);
        spec.delete_after = true;
        create(&spec, &srcs).unwrap();
        assert!(!root.exists());
        assert!(d.path().join("k.zip").exists());
    }

    #[test]
    fn existing_archive_is_never_overwritten() {
        let (d, root) = tree();
        let srcs = expand_sources(&[root]).unwrap();
        let dest = d.path().join("e.zip");
        std::fs::write(&dest, b"keep me").unwrap();
        assert!(create(&CreateSpec::new(dest.clone(), OutFmt::Zip), &srcs).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"keep me");
    }

    #[test]
    fn empty_archive_can_be_created() {
        let d = tempfile::tempdir().unwrap();
        for fmt in [OutFmt::Zip, OutFmt::SevenZ, OutFmt::TarGz] {
            let dest = d.path().join(format!("empty.{}", fmt.ext()));
            create(&CreateSpec::new(dest.clone(), fmt), &[])
                .unwrap_or_else(|e| panic!("{}: {e}", fmt.label()));
            assert!(list(&dest, "").unwrap().is_empty(), "{}", fmt.label());
        }
    }
}
