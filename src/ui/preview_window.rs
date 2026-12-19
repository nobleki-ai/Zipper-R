//! The preview window (text, hex, pictures with zoom).

use crate::*;

impl App {
    pub(crate) fn preview_window(&mut self, ctx: &egui::Context) {
        // ---- preview window
        if self.preview.is_some() {
            let mut open = true;
            let mut zoom = self.preview_zoom;
            let pdf_nav = self.preview_pdf.as_ref().map(|p| (p.page, p.count));
            let mut goto: Option<usize> = None;
            if let Some((title, body)) = &self.preview {
                let mid = ctx.content_rect().center();
                egui::Window::new(format!("Preview — {title}"))
                    .open(&mut open)
                    .default_pos(mid - vec2(360.0, 260.0))
                    .default_size([720.0, 480.0])
                    .min_size([320.0, 200.0])
                    .resizable(true)
                    .show(ctx, |ui| match body {
                        Body::Text(job) => {
                            egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.add(egui::Label::new(job.clone()).extend());
                                });
                        }
                        Body::Hex(dump) => {
                            ui.label(
                                RichText::new("Binary file — hex view")
                                    .size(12.0)
                                    .color(muted()),
                            );
                            egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(dump).monospace().size(12.0),
                                        )
                                        .extend(),
                                    );
                                });
                        }
                        Body::Image { tex, w, h, note } => {
                            let avail = ui.available_size() - vec2(0.0, 34.0);
                            let fit = (avail.x / w).min(avail.y / h).clamp(0.02, 1.0);
                            let current = if zoom <= 0.0 { fit } else { zoom };
                            ui.horizontal(|ui| {
                                if let Some((page, count)) = pdf_nav {
                                    if ui
                                        .add_enabled(page > 0, egui::Button::new("◀ Previous"))
                                        .clicked()
                                    {
                                        goto = Some(page - 1);
                                    }
                                    ui.label(format!("Page {} of {count}", page + 1));
                                    if ui
                                        .add_enabled(page + 1 < count, egui::Button::new("Next ▶"))
                                        .clicked()
                                    {
                                        goto = Some(page + 1);
                                    }
                                    ui.separator();
                                }
                                if ui.button("−").clicked() {
                                    zoom = (current * 0.8).max(0.02);
                                }
                                if ui.button("+").clicked() {
                                    zoom = (current * 1.25).min(32.0);
                                }
                                if ui.button("Fit").clicked() {
                                    zoom = 0.0;
                                }
                                if ui.button("100%").clicked() {
                                    zoom = 1.0;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0}%  ·  {} × {} px  {note}",
                                        current * 100.0,
                                        *w as u32,
                                        *h as u32
                                    ))
                                    .size(12.0)
                                    .color(muted()),
                                );
                            });
                            let scroll = egui::ScrollArea::both().auto_shrink([false, false]).show(
                                ui,
                                |ui| {
                                    ui.image((tex.id(), vec2(w * current, h * current)));
                                },
                            );
                            let over = ui.rect_contains_pointer(scroll.inner_rect);
                            let wheel = ui.input(|i| {
                                if i.modifiers.command {
                                    i.smooth_scroll_delta.y
                                } else {
                                    0.0
                                }
                            });
                            if over && wheel != 0.0 {
                                zoom = (current * (wheel * 0.004).exp()).clamp(0.02, 32.0);
                            }
                        }
                        Body::Msg(m) => {
                            ui.label(m);
                        }
                    });
            }
            self.preview_zoom = zoom;
            if let Some(p) = goto {
                self.goto_pdf_page(p);
            }
            if !open {
                self.preview = None;
                self.preview_pdf = None;
            }
        }
    }
}
