//! The Extract window.

use crate::*;

impl App {
    pub(crate) fn dialog_extract(&mut self, ctx: &egui::Context, selected_only: bool) {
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
                    if ui.checkbox(&mut self.extract_smart, "Smart extract: no doubled folder (one top folder goes straight in; otherwise a folder named after the archive)").changed() {
                        save_setting("smart", if self.extract_smart { "1" } else { "0" });
                    }
                    ui.checkbox(&mut self.extract_open, "Open destination folder when finished");
                    ui.add_space(8.0);
                    ui.add(egui::Label::new("Free space is checked before decoding. Files are staged in the destination; incomplete temporary files are removed on cancellation or failure. Completed replacements cannot be undone.").wrap());
                    ui.add(egui::Label::new("Required space uses the sizes reported by the archive. Some formats do not report sizes; unexpected disk-full errors are still reported.").wrap());
                    start = ui.add_enabled(self.job.is_none() && !self.extract_destination.trim().is_empty(), egui::Button::new("Extract")).clicked();
                });
        if !open {
            self.dialog = Dialog::None;
        }
        if start && let Some(path) = self.path.clone() {
            let selected = if selected_only {
                self.selected.iter().cloned().collect()
            } else {
                vec![]
            };
            let dest = PathBuf::from(self.extract_destination.trim());
            self.dialog = Dialog::None;
            self.extract_to(path, dest, selected, selected_only);
        }
    }
}
