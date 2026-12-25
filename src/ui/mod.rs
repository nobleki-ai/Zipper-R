//! Everything that draws the window. `ui()` below only decides the order of the parts.

mod dialogs;
mod panels;
mod preview_window;
mod table;
pub(crate) mod theme;
mod toolbar;
pub(crate) mod widgets;

use crate::*;

/// Facts about the current archive that several panels need; worked out once per frame.
pub(crate) struct Locals {
    pub(crate) has: bool,
    pub(crate) fname: Option<String>,
    pub(crate) parent_name: Option<String>,
    pub(crate) rows: Vec<Row>,
    pub(crate) sel_size: u64,
    pub(crate) sel_count: usize,
    pub(crate) single: Option<Row>,
    pub(crate) row_count: usize,
    pub(crate) dirty: bool,
    pub(crate) busy_line: Option<(String, f32, bool)>,
    pub(crate) enc_any: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.handle_drop(dropped);
        }

        self.frames += 1;
        ctx.request_repaint();
        if let Some(file) = self.shot.clone()
            && self.frames == 120
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |img| {
                    let (w, h) = (img.width() as u32, img.height() as u32);
                    let raw: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                    if let Some(parent) = std::path::Path::new(&file).parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = image::save_buffer(&file, &raw, w, h, image::ColorType::Rgba8);
                    std::process::exit(0);
                }),
            ));
        }

        if self.frames == 5
            && std::env::args().any(|a| a == "--demo-extract")
            && let (Some(p), Some(i)) = (
                self.path.clone(),
                std::env::args().position(|a| a == "--demo-extract"),
            )
            && let Some(d) = std::env::args().nth(i + 1)
        {
            self.extract_to(p, PathBuf::from(d), vec![], false);
        }
        if self.frames == 70
            && self.path.is_some()
            && std::env::args().any(|a| a == "--demo=extract")
        {
            self.extract_destination = demo::DESTINATION.into();
            self.dialog = Dialog::Extract(false);
        }
        if self.frames == 5 && std::env::args().any(|a| a == "--preview-first") {
            let target = self
                .entries
                .iter()
                .find(|e| !e.is_dir && e.path.ends_with(".txt"))
                .map(|e| e.path.clone());
            if let Some(t) = target {
                self.selected.insert(t);
                self.view(&ctx);
            }
        }
        if self.cli.is_some() {
            self.cli_frame(ui);
            return;
        }
        let has = self.path.is_some();
        let fname = self.path.as_ref().map(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });
        let parent_name = self
            .source
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let rows = self.rows();
        let sel_rows: Vec<&Row> = rows
            .iter()
            .filter(|r| self.selected.contains(&r.full))
            .collect();
        let sel_size: u64 = sel_rows.iter().map(|r| r.size).sum();
        let sel_count = sel_rows.len();
        let single: Option<Row> = if sel_count == 1 {
            let r = sel_rows[0];
            Some(Row {
                name: r.name.clone(),
                full: r.full.clone(),
                is_dir: r.is_dir,
                size: r.size,
                packed: r.packed,
                modified: r.modified.clone(),
                crc: r.crc,
                enc: r.enc,
            })
        } else {
            None
        };
        let row_count = rows.len();
        let dirty = self.dirty();
        let busy_line = self.job_line();
        let enc_any = archive::is_encrypted(&self.entries) || self.force_locked;
        let (k_z, k_y, k_s, k_shift) = ctx.input(|i| {
            let c = i.modifiers.command;
            (
                c && i.key_pressed(egui::Key::Z),
                c && i.key_pressed(egui::Key::Y),
                c && i.key_pressed(egui::Key::S),
                i.modifiers.shift,
            )
        });
        if k_z && !k_shift {
            self.undo_redo(true);
        } else if k_y || (k_z && k_shift) {
            self.undo_redo(false);
        } else if k_s && k_shift && has {
            self.dialog = Dialog::SaveAs;
        } else if k_s {
            self.save();
        }

        let l = Locals {
            has,
            fname,
            parent_name,
            rows,
            sel_size,
            sel_count,
            single,
            row_count,
            dirty,
            busy_line,
            enc_any,
        };
        let mut flip_theme = false;
        self.panel_header(ui, &ctx, &l, &mut flip_theme);

        self.dialogs(&ctx);
        self.create_dialog(&ctx);
        if flip_theme {
            self.toggle_dark(&ctx);
        }
        self.poll_job(&ctx);
        Self::progress_window(&mut self.job, &ctx);
        self.check_watches();

        // ---- close warning
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Some(j) = &mut self.job {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                j.background = false;
                self.fail(
                    "An operation is running. Cancel it or minimize the window to keep it working."
                        .into(),
                );
            } else if self.dirty() && !self.quit {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Dialog::ConfirmClose;
            } else {
                let _ = std::fs::remove_dir_all(self.tmp_dir());
            }
        }

        self.preview_window(&ctx);

        // ---- keyboard shortcuts for editing
        if !ctx.egui_wants_keyboard_input() && self.dialog == Dialog::None && has {
            if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                self.open_rename();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selected.is_empty() {
                self.dialog = Dialog::ConfirmDelete;
            }
        }

        self.panel_bottom(ui, &ctx, &l);
        self.panel_toolbar(ui, &ctx, &l);
        self.panel_nav(ui, &ctx, &l);
        self.panel_banner(ui, &ctx, &l);
        self.panel_sidebar(ui, &ctx, &l);
        self.panel_details(ui, &ctx, &l);
        self.panel_table(ui, &ctx, frame, &l);
    }
}
