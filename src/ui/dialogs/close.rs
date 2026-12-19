//! The "unsaved changes" window shown when closing.

use crate::*;

impl App {
    pub(crate) fn dialog_confirm_close(&mut self, ctx: &egui::Context) {
        let mut act = 0;
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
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
    }
}
