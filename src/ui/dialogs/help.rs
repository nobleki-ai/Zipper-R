//! The Help window (with About and Check for updates).

use crate::*;

impl App {
    pub(crate) fn dialog_help(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("Help").open(&mut open).default_width(730.0).resizable(true)
                .collapsible(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    egui::ScrollArea::both().max_height(480.0).show(ui, |ui| {
                        let logo = self.logo_tex.clone();
                        ui.horizontal(|ui| {
                            if let Some(t) = &logo {
                                ui.image((t.id(), vec2(44.0, 44.0)));
                            }
                            ui.heading(format!("Zipper-R {}", update::VERSION));
                        });
                        ui.label("A small, free archive manager. MIT licence.");
                        if ui.add(egui::Label::new(RichText::new(update::REPO_URL).color(BLUE).underline()).sense(Sense::click())).clicked() {
                            let _ = update::open_url(update::REPO_URL);
                        }
                        ui.horizontal(|ui| {
                            if ui.add_enabled(self.job.is_none(), egui::Button::new("Check for updates")).clicked() {
                                self.update_msg = "Checking…".into();
                                self.update_url = None;
                                self.spawn_job("Checking for updates", "GitHub", 0, 0, || JobOut::Update(update::check()));
                            }
                            if !self.update_msg.is_empty() {
                                ui.label(self.update_msg.clone());
                            }
                            if let Some(url) = self.update_url.clone() && ui.button("Open the download page").clicked() {
                                let _ = update::open_url(&url);
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Open-source licences").clicked()
                                && let Err(e) = open_notices()
                            {
                                self.fail(format!("Could not open the licence list: {e}"));
                            }
                            if ui.button("Open crash reports folder").clicked()
                                && let Err(e) = open_crash_folder()
                            {
                                self.fail(format!("Could not open the crash reports folder: {e}"));
                            }
                        });
                        ui.label(RichText::new("Nothing is downloaded or installed automatically.").size(12.0).color(muted()));
                        ui.add_space(10.0);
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
        if !open {
            self.dialog = Dialog::None;
        }
    }
}
