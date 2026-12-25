//! Pop-up windows. `dialogs()` picks the right one; the bigger ones live in their own files.

mod close;
mod extract;
mod help;
mod settings;

use crate::*;

impl App {
    /// Shows the small pop-up windows (password, split size, delete confirmation, settings…).
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        if self.dialog == Dialog::None {
            return;
        }
        let d = self.dialog;
        if let Dialog::Extract(selected_only) = d {
            self.dialog_extract(ctx, selected_only);
            return;
        }
        if d == Dialog::Help {
            self.dialog_help(ctx);
            return;
        }
        if d == Dialog::ConfirmClose {
            self.dialog_confirm_close(ctx);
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
            Dialog::AddChoice => "Add to archive",
            Dialog::Leftovers => "Leftover temporary files",
            Dialog::LimitHit => "Stopped for safety",
            Dialog::UpdateArchive => "File changed",
            Dialog::Batch => "Extract each to its own folder",
            Dialog::BatchSummary => "Batch finished",
            Dialog::Checksums => "Checksums",
            Dialog::MacroWarn => "Macros",
            Dialog::Extract(_) | Dialog::Help | Dialog::ConfirmClose | Dialog::None => "",
        };
        let (mut go, mut cancel, mut theme) = (false, false, false);
        let mut try_saved: Option<Act> = None;
        egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            match d {
                Dialog::Password(act) => {
                    ui.label("This archive is protected. Enter its password:");
                    ui.add(egui::TextEdit::singleline(&mut self.in1).password(true));
                    if self.vault_has_items() && ui.button("Try saved passwords").clicked() {
                        try_saved = Some(act);
                    }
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
                    ui.label(format!("{} will be removed from the archive.", plural(self.selected.len(), "item")));
                }
                Dialog::Rename | Dialog::NewFolder => {
                    ui.label(if d == Dialog::Rename { "New name:" } else { "Folder name:" });
                    ui.add(egui::TextEdit::singleline(&mut self.in1));
                }
                Dialog::SaveAs => {
                    ui.label("Save a copy converted to:");
                    for (i, f) in archive::OutFmt::ALL.iter().enumerate() {
                        if *f == archive::OutFmt::Rar && !self.rar_enabled {
                            continue;
                        }
                        ui.radio_value(&mut self.fmt_idx, i, f.label());
                    }
                }
                Dialog::Settings => self.settings_body(ui, &mut theme),
                Dialog::Leftovers => {
                    ui.label("An earlier save or conversion of this archive was interrupted and left temporary files next to it:");
                    for f in self.leftovers.iter().take(5) {
                        let size = std::fs::metadata(f).map(|m| human(m.len())).unwrap_or_default();
                        ui.label(RichText::new(format!("{} ({size})", f.file_name().unwrap_or_default().to_string_lossy())).size(12.0).color(muted()));
                    }
                    if self.leftovers.len() > 5 {
                        ui.label(RichText::new(format!("… and {} more", self.leftovers.len() - 5)).size(12.0).color(muted()));
                    }
                    ui.label("Remove them? Your archive itself is not touched.");
                }
                Dialog::Batch => {
                    ui.set_max_width(440.0);
                    ui.label(format!("{} selected:", plural(self.batch_files.len(), "archive")));
                    for f in self.batch_files.iter().take(6) {
                        ui.label(RichText::new(f.file_name().unwrap_or_default().to_string_lossy().to_string()).size(12.0).color(muted()));
                    }
                    if self.batch_files.len() > 6 {
                        ui.label(RichText::new(format!("… and {} more", self.batch_files.len() - 6)).size(12.0).color(muted()));
                    }
                    ui.add_space(6.0);
                    if ui.radio(self.batch_dest.is_none(), "Each folder next to its archive").clicked() {
                        self.batch_dest = None;
                    }
                    let into = self.batch_dest.as_ref().map(|d| format!("All folders inside: {}", d.display())).unwrap_or_else(|| "All folders inside one folder…".into());
                    if ui.radio(self.batch_dest.is_some(), into).clicked()
                        && let Some(d) = rfd::FileDialog::new().set_title("Folder for the results").pick_folder()
                    {
                        self.batch_dest = Some(d);
                    }
                    ui.checkbox(&mut self.extract_smart, "Smart extract: no doubled folder");
                    ui.label(RichText::new("Existing files are never overwritten. Passwords saved in Settings are tried on protected archives.").size(12.0).color(muted()));
                }
                Dialog::BatchSummary => {
                    ui.set_max_width(480.0);
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.label(self.batch_summary.clone());
                    });
                }
                Dialog::Checksums => {
                    ui.set_max_width(560.0);
                    if !self.sums_msg.is_empty() {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            ui.label(RichText::new(self.sums_msg.clone()).monospace().size(12.0));
                        });
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (name, s) in &self.sums_text {
                            ui.label(RichText::new(name).strong());
                            let rows = [("CRC-32", format!("{:08x}", s.crc32)), ("SHA-256", s.sha256.clone()), ("MD5", s.md5.clone())];
                            for (label, value) in rows {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{label:<8}")).monospace().size(12.0).color(muted()));
                                    ui.label(RichText::new(&value).monospace().size(12.0));
                                    if ui.small_button("Copy").clicked() {
                                        ui.ctx().copy_text(value.clone());
                                    }
                                });
                            }
                            ui.label(RichText::new(format!("Size {}", human(s.size))).size(12.0).color(muted()));
                            ui.add_space(6.0);
                        }
                    });
                    ui.horizontal(|ui| {
                        if !self.sums_text.is_empty() && ui.button("Copy all").clicked() {
                            let all: String = self.sums_text.iter().map(|(n, s)| format!("{n}\nCRC-32 {:08x}\nSHA-256 {}\nMD5 {}\n\n", s.crc32, s.sha256, s.md5)).collect();
                            ui.ctx().copy_text(all);
                        }
                        if ui.button("Verify with checksum file…").clicked() {
                            self.dialog = Dialog::None;
                            self.verify_checksum_file();
                        }
                    });
                }
                Dialog::MacroWarn => {
                    ui.set_max_width(400.0);
                    ui.label(RichText::new("This file can contain macros").strong());
                    ui.label("This file can contain macros – open it only if you trust the archive.");
                }
                Dialog::UpdateArchive => {
                    let name = self
                        .update_idx
                        .and_then(|i| self.watches.get(i))
                        .and_then(|w| w.file.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    ui.label(RichText::new(format!("{name} was changed")).strong());
                    ui.label("Update the archive with the new version?");
                }
                Dialog::LimitHit => {
                    ui.set_max_width(420.0);
                    ui.label(self.limit_msg.clone());
                    ui.add_space(4.0);
                    ui.label(RichText::new("Extraction was stopped before it could fill your disk. Choose Allow once only if you trust this archive. The limits can be changed in Settings.").size(12.0).color(muted()));
                }
                Dialog::AddChoice => {
                    ui.label("What do you want to add?");
                    ui.radio_value(&mut self.add_folder, false, "Files");
                    ui.radio_value(&mut self.add_folder, true, "A folder (with everything inside it)");
                    ui.label(RichText::new("You can also drop files or folders onto the window.").size(12.0).color(muted()));
                }
                Dialog::Extract(_) | Dialog::Help | Dialog::ConfirmClose | Dialog::None => {}
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(if d == Dialog::LimitHit { "Allow once" } else if d == Dialog::Leftovers { "Remove them" } else if d == Dialog::UpdateArchive { "Update archive" } else if d == Dialog::Batch { "Extract each" } else if d == Dialog::MacroWarn { "Open" } else if d == Dialog::BatchSummary || d == Dialog::Checksums { "Close" } else { "OK" }).clicked() {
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
        if let Some(act) = try_saved {
            self.dialog = Dialog::None;
            self.try_saved_passwords(act, ctx);
        }
        if cancel {
            self.dialog = Dialog::None;
            if d == Dialog::LimitHit {
                self.retry = None;
            }
            if d == Dialog::MacroWarn {
                self.macro_ok = false;
            }
            if d == Dialog::UpdateArchive {
                self.update_archive_from_watch(false);
            }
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
                Dialog::AddChoice => {
                    let f = self.add_folder;
                    self.pick_and_add(f)
                }
                Dialog::Leftovers => self.remove_leftovers(),
                Dialog::MacroWarn => {
                    self.macro_ok = true;
                    self.view_file(ctx, true);
                }
                Dialog::UpdateArchive => self.update_archive_from_watch(true),
                Dialog::Batch => self.run_batch(),
                Dialog::BatchSummary | Dialog::Checksums => {}
                Dialog::LimitHit => {
                    progress::allow_once();
                    if let Some(r) = self.retry.take() {
                        r(self);
                    }
                }
                Dialog::Settings
                | Dialog::Extract(_)
                | Dialog::Help
                | Dialog::ConfirmClose
                | Dialog::None => {}
            }
        }
    }
}
