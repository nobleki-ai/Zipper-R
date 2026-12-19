//! The Settings window.

use crate::*;

impl App {
    pub(crate) fn settings_body(&mut self, ui: &mut egui::Ui, theme: &mut bool) {
        let mut dark = dk();
        if ui.checkbox(&mut dark, "Dark mode").changed() {
            *theme = true;
        }
        ui.add_space(6.0);
        ui.label("Compression level used by Add and Encrypt:");
        egui::ComboBox::from_id_salt("comp")
            .selected_text(["Store", "Fast", "Normal", "Maximum"][self.level_idx])
            .show_ui(ui, |ui| {
                for (i, l) in ["Store", "Fast", "Normal", "Maximum"].iter().enumerate() {
                    ui.selectable_value(&mut self.level_idx, i, *l);
                }
            });
        ui.add_space(8.0);
        ui.add_space(8.0);
        ui.label(RichText::new("SAFETY").size(11.0).strong().color(muted()));
        let mut changed = ui
            .checkbox(
                &mut self.limits_on,
                "Stop archives that expand suspiciously (zip-bomb protection)",
            )
            .changed();
        ui.horizontal(|ui| {
            ui.label("Largest allowed ratio");
            changed |= ui
                .add_enabled(
                    self.limits_on,
                    egui::DragValue::new(&mut self.max_ratio)
                        .range(2..=100_000)
                        .suffix(" : 1"),
                )
                .changed();
        });
        ui.label(RichText::new("Also stops a file that grows more than 10% past the size the archive reports. When it happens you can choose Allow once.").size(12.0).color(muted()));
        if changed {
            progress::set_limits(self.limits_on, self.max_ratio);
            save_setting("bomb", if self.limits_on { "1" } else { "0" });
            save_setting("ratio", &self.max_ratio.to_string());
        }
        if ui
            .checkbox(
                &mut self.motw_on,
                "Mark extracted files as downloaded when the archive was (Windows)",
            )
            .changed()
        {
            extraction::set_motw(self.motw_on);
            save_setting("motw", if self.motw_on { "1" } else { "0" });
        }
        ui.add_space(8.0);
        ui.add_space(8.0);
        ui.label(
            RichText::new("SAVED PASSWORDS")
                .size(11.0)
                .strong()
                .color(muted()),
        );
        let store = if cfg!(windows) {
            "Windows"
        } else if cfg!(target_os = "macos") {
            "the macOS Keychain"
        } else {
            "the system secret service"
        };
        if ui
            .checkbox(&mut self.save_pw, "Remember passwords that open an archive")
            .changed()
        {
            save_setting("savepw", if self.save_pw { "1" } else { "0" });
        }
        ui.label(RichText::new(format!("Off by default. When on, passwords are stored encrypted by {store}, only for your account, and offered as \"Try saved passwords\".")).size(12.0).color(muted()));
        let mut forget: Option<usize> = None;
        for (i, s) in self.saved_list.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}  ••••••••", s.label)).size(12.5));
                if ui.small_button("Remove").clicked() {
                    forget = Some(i);
                }
            });
        }
        if let Some(i) = forget {
            match self.vault.remove(i) {
                Ok(()) => self.saved_list = self.vault.list(),
                Err(e) => self.fail(e),
            }
        }
        if !self.saved_list.is_empty() && ui.button("Forget all saved passwords").clicked() {
            match self.vault.clear() {
                Ok(()) => self.saved_list.clear(),
                Err(e) => self.fail(e),
            }
        }
        #[cfg(windows)]
        {
            ui.add_space(8.0);
            ui.label(
                RichText::new("INTEGRATION")
                    .size(11.0)
                    .strong()
                    .color(muted()),
            );
            let (mut menu, mut assoc) = (self.shell_menu, self.shell_assoc);
            if ui
                .checkbox(&mut menu, "Add Zipper-R to the right-click menu")
                .changed()
            {
                self.set_shell(true, menu);
            }
            if ui
                .checkbox(&mut assoc, "Open archives with Zipper-R")
                .changed()
            {
                self.set_shell(false, assoc);
            }
            ui.label(RichText::new("Only your own Windows account is changed — no administrator rights. Nothing is added unless you tick it.").size(12.0).color(muted()));
            if ui.button("Remove all Zipper-R entries").clicked() {
                shell::remove_all(shell::CLASSES);
                shell::notify_changed();
                self.shell_refresh();
                self.ok("Removed Zipper-R from the right-click menu and file associations".into());
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new("ADVANCED").size(11.0).strong().color(muted()));
        if ui
            .checkbox(&mut self.rar_enabled, "Allow creating RAR archives")
            .changed()
        {
            save_setting("rar", if self.rar_enabled { "1" } else { "0" });
        }
        ui.label(RichText::new("Off by default: RAR is a closed format. ZIP (opens everywhere) or 7z (smallest) are suggested instead. Reading RAR files is always available.").size(12.0).color(muted()));
        ui.label(
            RichText::new(format!(
                "Zipper-R {} · free & open source",
                env!("CARGO_PKG_VERSION")
            ))
            .color(muted()),
        );
    }
}
