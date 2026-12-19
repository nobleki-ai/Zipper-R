//! The file table in the middle of the window.

use super::Locals;
use crate::*;

impl App {
    pub(crate) fn panel_table(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        frame: &mut eframe::Frame,
        l: &Locals,
    ) {
        let has = l.has;
        let rows = &l.rows;
        let enc_any = l.enc_any;
        // ---- table
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg())).show_inside(ui, |ui| {
            let w = ui.available_width();
            let x = ui.min_rect().left();
            let cols = |f: f32| x + w * f;
            let (hr, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
            let hf = FontId::proportional(11.5);
            // (label, anchor fraction, right-aligned)
            let heads = [("NAME", 0.0, false), ("SIZE", 0.445, true), ("PACKED", 0.54, true), ("RATIO", 0.625, true), ("TYPE", 0.648, false), ("MODIFIED", 0.775, false)];
            for (i, (label, f, right)) in heads.iter().enumerate() {
                let ax = if i == 0 { x + 12.0 } else { cols(*f) };
                let active = self.sort_col == i;
                let colr = if active { ink() } else { muted() };
                let rect = ui.painter().text(pos2(ax, hr.center().y), if *right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER }, *label, hf.clone(), colr);
                if active {
                    let ax2 = rect.right() + 8.0;
                    caret_sort(ui.painter(), pos2(ax2, hr.center().y), self.sort_asc);
                }
                let hit = ui.interact(rect.expand2(vec2(10.0, 10.0)), ui.id().with(("sort", i)), Sense::click());
                if hit.clicked() {
                    if self.sort_col == i {
                        self.sort_asc = !self.sort_asc;
                    } else {
                        self.sort_col = i;
                        self.sort_asc = true;
                    }
                }
            }
            ui.painter().hline(hr.x_range(), hr.bottom(), Stroke::new(1.0, ln()));

            if rows.is_empty() {
                let msg = if has { "Nothing here" } else { "Drop an archive here, or press Open\nzip · rar · 7z · iso · tar · gz · cab · cpio · lzh" };
                let r = ui.available_rect_before_wrap();
                ui.painter().text(r.center() - vec2(0.0, 40.0), Align2::CENTER_CENTER, msg, FontId::proportional(17.0), muted());
                if !has {
                    let b = Rect::from_center_size(r.center() + vec2(0.0, 20.0), vec2(150.0, 34.0));
                    let resp = ui.interact(b, ui.id().with("openbtn"), Sense::click());
                    ui.painter().rect_filled(b, 8.0, BLUE);
                    ui.painter().text(b.center(), Align2::CENTER_CENTER, "Open archive…", FontId::proportional(14.0), Color32::WHITE);
                    if resp.clicked() {
                        self.pick_open(None);
                    }
                }
                return;
            }

            let mut clicked: Option<(String, bool)> = None;
            let mut opened: Option<String> = None;
            let mut drag_req: Option<String> = None;
            let mut menu_sel: Option<String> = None;
            let mut action: u8 = 0;
            let ctrl = ctx.input(|i| i.modifiers.command);
            egui::ScrollArea::vertical().auto_shrink([false, true]).show_rows(ui, 39.0, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for r in &rows[range] {
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 39.0), Sense::click_and_drag());
                    let sel = self.selected.contains(&r.full);
                    let p = ui.painter();
                    if sel {
                        p.rect_filled(rect, 0.0, hilite());
                        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 0.0, BLUE);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 0.0, hov());
                    }
                    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, soft()));
                    let cy = rect.center().y;
                    let f = FontId::proportional(13.5);
                    let name_col = if sel { onhi() } else { ink() };
                    if r.is_dir {
                        icons::draw(p, Icon::FolderFill, pos2(x + 28.0, cy), 17.0, AMBER);
                    } else {
                        badge(p, pos2(x + 28.0, cy), &r.name, sel, false);
                    }
                    let name_rect = p.with_clip_rect(Rect::from_min_max(rect.min, pos2(cols(0.37), rect.max.y))).text(pos2(x + 52.0, cy), Align2::LEFT_CENTER, &r.name, f.clone(), name_col);
                    if r.enc {
                        icons::draw(p, Icon::Lock, pos2(name_rect.right().min(cols(0.37) - 10.0) + 14.0, cy), 12.0, PURPLE);
                    }
                    let dash = "—".to_string();
                    let size = if r.is_dir { dash.clone() } else { human(r.size) };
                    let packed = r.packed.filter(|_| !r.is_dir).map(human).unwrap_or(dash.clone());
                    let ratio = match r.packed {
                        Some(pk) if !r.is_dir && r.size > 0 => format!("{:.0}%", (1.0 - pk as f64 / r.size as f64).max(0.0) * 100.0),
                        _ => dash.clone(),
                    };
                    let ty = type_of(&r.name, r.is_dir);
                    let ty_col = if ty == "No extension" { muted() } else { ink() };
                    p.text(pos2(cols(0.445), cy), Align2::RIGHT_CENTER, size, f.clone(), ink());
                    p.text(pos2(cols(0.54), cy), Align2::RIGHT_CENTER, packed, f.clone(), ink());
                    p.text(pos2(cols(0.625), cy), Align2::RIGHT_CENTER, ratio, f.clone(), ink());
                    p.text(pos2(cols(0.648), cy), Align2::LEFT_CENTER, ty, f.clone(), ty_col);
                    p.text(pos2(cols(0.775), cy), Align2::LEFT_CENTER, if r.modified.is_empty() { "—" } else { &r.modified }, f, ink());
                    if resp.clicked() {
                        clicked = Some((r.full.clone(), ctrl));
                    }
                    if resp.double_clicked() && r.is_dir {
                        opened = Some(r.full.clone());
                    } else if resp.double_clicked() {
                        clicked = Some((r.full.clone(), false));
                        action = 5;
                    }
                    if resp.drag_started() {
                        drag_req = Some(r.full.clone());
                    }
                    if resp.secondary_clicked() && !sel {
                        menu_sel = Some(r.full.clone());
                    }
                    resp.context_menu(|ui| {
                        for (label, a) in [("Preview", 1u8), ("Rename", 2), ("Delete", 3), ("Extract…", 4)] {
                            if ui.button(label).clicked() {
                                action = a;
                                ui.close();
                            }
                        }
                    });
                }
            });
            {
                let free = ui.available_rect_before_wrap();
                if free.height() > 110.0 {
                    let zw = (free.width() - 32.0).min(440.0);
                    let zh = (free.height() - 32.0).min(150.0);
                    let z = Rect::from_center_size(pos2(free.center().x, free.top() + 16.0 + zh / 2.0), vec2(zw, zh));
                    let st = Stroke::new(1.0, ln());
                    let c = [z.left_top(), z.right_top(), z.right_bottom(), z.left_bottom(), z.left_top()];
                    for k in 0..4 {
                        ui.painter().extend(egui::Shape::dashed_line(&[c[k], c[k + 1]], st, 5.0, 4.0));
                    }
                    let cx = z.center().x;
                    let cy = z.center().y;
                    icons::draw(ui.painter(), Icon::Download, pos2(cx, cy - 26.0), 20.0, muted());
                    let a = ui.painter().layout_no_wrap("Drop files here".into(), FontId::proportional(13.0), ink());
                    let b = ui.painter().layout_no_wrap(" to add them to this folder".into(), FontId::proportional(13.0), muted());
                    let tw = a.size().x + b.size().x;
                    let ax = cx - tw / 2.0;
                    let bx = ax + a.size().x;
                    ui.painter().galley(pos2(ax, cy - 2.0), a, ink());
                    ui.painter().galley(pos2(bx, cy - 2.0), b, muted());
                    if enc_any && self.password.is_empty() {
                        ui.painter().text(pos2(cx, cy + 22.0), Align2::CENTER_CENTER, "Sizes, ratios and dates show once the password is entered", FontId::proportional(12.0), muted());
                    }
                }
            }
            if let Some((full, add)) = clicked {
                self.status.clear();
                if add {
                    if !self.selected.remove(&full) {
                        self.selected.insert(full);
                    }
                } else {
                    self.selected.clear();
                    self.selected.insert(full);
                }
            }
            if let Some(m) = menu_sel {
                self.selected.clear();
                self.selected.insert(m);
            }
            match action {
                1 => self.view(ctx),
                2 => self.open_rename(),
                3 if !self.selected.is_empty() => self.dialog = Dialog::ConfirmDelete,
                4 => self.extract(true),
                5 => self.double_click_open(ctx),
                _ => {}
            }
            if let Some(full) = drag_req {
                let items: Vec<String> = if self.selected.contains(&full) { self.selected.iter().cloned().collect() } else { vec![full] };
                self.drag_out(frame, items);
            }
            if let Some(d) = opened {
                self.filter.clear();
                self.selected.clear();
                self.goto(d.split('/').map(String::from).collect());
            }
        });
    }
}
