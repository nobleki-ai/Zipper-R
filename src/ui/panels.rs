//! The header, bottom bar, left sidebar and right details panel.

use super::Locals;
use crate::*;

impl App {
    pub(crate) fn panel_header(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        l: &Locals,
        flip_theme: &mut bool,
    ) {
        let dirty = l.dirty;
        let enc_any = l.enc_any;
        // ---- dark header
        egui::Panel::top("hdr")
            .frame(
                egui::Frame::new()
                    .fill(HDR)
                    .inner_margin(egui::Margin::symmetric(14, 9)),
            )
            .show_inside(ui, |ui| {
                let bar = ui.available_rect_before_wrap();
                let drag = ui.interact(
                    Rect::from_min_size(bar.min, vec2(bar.width() - 150.0, 28.0)),
                    ui.id().with("drag"),
                    Sense::click_and_drag(),
                );
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
                }
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    ui.painter().rect_filled(r, 6.0, BLUE);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "Z",
                        FontId::proportional(15.0),
                        Color32::WHITE,
                    );
                    ui.label(
                        RichText::new("Zipper-R")
                            .strong()
                            .size(15.0)
                            .color(Color32::WHITE),
                    );
                    if enc_any {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(59, 35, 110))
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                    icons::draw(
                                        ui.painter(),
                                        Icon::Lock,
                                        r.center(),
                                        11.0,
                                        Color32::from_rgb(196, 181, 253),
                                    );
                                    ui.label(
                                        RichText::new("Encrypted")
                                            .size(11.5)
                                            .color(Color32::from_rgb(196, 181, 253)),
                                    );
                                });
                            });
                    }
                    if dirty {
                        ui.label(RichText::new("● Unsaved changes").size(12.0).color(AMBER));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let g = Color32::from_gray(200);
                        for kind in 0..3 {
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(36.0, 26.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    r,
                                    6.0,
                                    if kind == 0 {
                                        Color32::from_rgb(220, 38, 38)
                                    } else {
                                        Color32::from_rgb(55, 65, 81)
                                    },
                                );
                            }
                            let c = r.center();
                            let st = Stroke::new(1.4, g);
                            let p = ui.painter();
                            match kind {
                                0 => {
                                    p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                                    p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
                                }
                                1 => {
                                    p.rect_stroke(
                                        Rect::from_center_size(c, vec2(10.0, 10.0)),
                                        1.0,
                                        st,
                                        StrokeKind::Inside,
                                    );
                                }
                                _ => {
                                    p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
                                }
                            }
                            if resp.clicked() {
                                match kind {
                                    0 => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                    1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                                        !maxed,
                                    )),
                                    _ => ctx
                                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                                }
                            }
                        }
                        ui.add_space(6.0);
                        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 26.0), Sense::click());
                        let resp = resp.on_hover_text(if dk() {
                            "Switch to light mode"
                        } else {
                            "Switch to dark mode"
                        });
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(r, 6.0, Color32::from_rgb(55, 65, 81));
                        }
                        let c = r.center();
                        let g = Color32::from_gray(200);
                        if dk() {
                            ui.painter().circle_stroke(c, 4.0, Stroke::new(1.4, g));
                            for i in 0..8 {
                                let (s, co) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                                ui.painter().line_segment(
                                    [c + vec2(co * 6.5, s * 6.5), c + vec2(co * 9.0, s * 9.0)],
                                    Stroke::new(1.4, g),
                                );
                            }
                        } else {
                            ui.painter().circle_filled(c, 7.0, g);
                            ui.painter().circle_filled(c + vec2(3.5, -3.0), 6.0, HDR);
                        }
                        if resp.clicked() {
                            *flip_theme = true;
                        }
                    });
                });
            });
    }

    pub(crate) fn panel_bottom(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, l: &Locals) {
        let has = l.has;
        let fname = l.fname.clone();
        let parent_name = l.parent_name.clone();
        let sel_size = l.sel_size;
        let sel_count = l.sel_count;
        let row_count = l.row_count;
        let busy_line = &l.busy_line;
        // ---- bottom bar
        egui::Panel::bottom("bottom")
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .stroke(Stroke::new(1.0, ln()))
                    .inner_margin(egui::Margin::symmetric(16, 11)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    let busy_now = busy_line.is_some();
                    if let Some((text, frac, known)) = &busy_line {
                        ui.spinner();
                        ui.label(RichText::new(text).strong().color(ink()));
                        if let Some(j) = &mut self.job {
                            if ui.small_button("Show progress").clicked() {
                                j.background = false;
                            }
                            if ui
                                .add_enabled(
                                    !j.progress.cancel.is_cancelled(),
                                    egui::Button::new("Cancel").small(),
                                )
                                .clicked()
                            {
                                j.progress.cancel.cancel();
                            }
                        }
                        ui.add_space(8.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(120.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(rect, 4.0, soft());
                        if *known {
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    rect.min,
                                    vec2((rect.width() * frac).max(6.0), rect.height()),
                                ),
                                4.0,
                                BLUE,
                            );
                        } else {
                            let t = ui.input(|i| i.time) as f32;
                            let w = rect.width() * 0.3;
                            let x = rect.left() + ((t * 0.7) % 1.0) * (rect.width() - w);
                            ui.painter().rect_filled(
                                Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height())),
                                4.0,
                                BLUE,
                            );
                        }
                    }
                    if !busy_now {
                        if sel_count > 0 {
                            ui.label(
                                RichText::new(format!("{sel_count} of {row_count} items"))
                                    .strong()
                                    .color(ink()),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "in this folder · {} selected",
                                    human(sel_size)
                                ))
                                .color(muted()),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!("{row_count} items"))
                                    .strong()
                                    .color(ink()),
                            );
                            ui.label(
                                RichText::new("in this folder · none selected").color(muted()),
                            );
                        }
                        ui.add_space(10.0);
                        if !self.status.is_empty() {
                            let col = if self.error {
                                RED
                            } else {
                                Color32::from_rgb(22, 163, 74)
                            };
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.0, col);
                            let reserved = if self.last_destination.is_some() {
                                370.0
                            } else {
                                215.0
                            };
                            ui.add_sized(
                                vec2((ui.available_width() - reserved).max(0.0), 20.0),
                                egui::Label::new(RichText::new(&self.status).color(col)).truncate(),
                            )
                            .on_hover_text(&self.status);
                        } else if let Some(n) = &fname {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                            icons::draw(ui.painter(), Icon::Download, r.center(), 12.0, muted());
                            let loc = parent_name.clone().unwrap_or_default();
                            ui.label(
                                RichText::new(format!("{loc} › {n}"))
                                    .size(12.0)
                                    .color(muted()),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn(
                            ui,
                            200.0,
                            "Extract selected",
                            Some(Icon::Download),
                            BLUE,
                            Color32::WHITE,
                            has && sel_count > 0,
                        ) {
                            self.extract(true);
                        }
                        if !busy_now
                            && let Some(dir) = self.last_destination.clone()
                            && ui.button("Open destination").clicked()
                            && let Err(e) = launch_folder(&dir)
                        {
                            self.fail(format!("Could not open destination: {e}"));
                        }
                    });
                });
            });
    }

    pub(crate) fn panel_sidebar(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, l: &Locals) {
        let fname = l.fname.clone();
        // ---- left sidebar
        egui::Panel::left("side")
            .default_size(180.0)
            .min_size(140.0)
            .max_size(360.0)
            .resizable(true)
            .frame(
                egui::Frame::new()
                    .fill(side())
                    .stroke(Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(10, 14)),
            )
            .show_inside(ui, |ui| {
                let recent: Vec<PathBuf> = self
                    .recent
                    .iter()
                    .filter(|p| Some(*p) != self.source.as_ref())
                    .take(4)
                    .cloned()
                    .collect();
                let mut open_recent: Option<PathBuf> = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("LOCATIONS")
                                .size(11.0)
                                .strong()
                                .color(muted()),
                        );
                        ui.add_space(6.0);
                        for (icon, name) in [
                            (Icon::Monitor, "Desktop"),
                            (Icon::Doc, "Documents"),
                            (Icon::Download, "Downloads"),
                        ] {
                            if side_item(ui, icon, name) {
                                self.pick_open(home(name));
                            }
                        }
                        if !recent.is_empty() {
                            ui.add_space(16.0);
                            ui.label(RichText::new("RECENT").size(11.0).strong().color(muted()));
                            ui.add_space(6.0);
                            for r in &recent {
                                let n = r
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                let ext = n
                                    .rsplit_once('.')
                                    .map(|x| x.1.to_uppercase())
                                    .unwrap_or_default();
                                let badge_txt: String = ext.chars().take(3).collect();
                                if recent_item(ui, &badge_txt, &n, &r.to_string_lossy()) {
                                    open_recent = Some(r.clone());
                                }
                            }
                        }
                        ui.add_space(16.0);
                        ui.label(RichText::new("ARCHIVE").size(11.0).strong().color(muted()));
                        ui.add_space(6.0);
                        if let Some(n) = &fname {
                            let folders = self.folders();
                            let base = self.base.join("/");
                            let root_label =
                                self.base.last().cloned().unwrap_or_else(|| {
                                    n.split('.').next().unwrap_or(n).to_string()
                                });
                            let (r, _) =
                                tree_item(ui, 0, true, true, &root_label, self.cwd == self.base);
                            if r {
                                self.goto(self.base.clone());
                            }
                            let has_children =
                                |f: &str| folders.iter().any(|o| o.starts_with(&format!("{f}/")));
                            for f in &folders {
                                let rel = if base.is_empty() {
                                    Some(f.as_str())
                                } else {
                                    f.strip_prefix(&format!("{base}/"))
                                };
                                let Some(rel) = rel else { continue };
                                let depth = rel.matches('/').count() + 1;
                                // every ancestor below the root must be expanded
                                let mut visible = true;
                                let mut acc = if base.is_empty() {
                                    String::new()
                                } else {
                                    format!("{base}/")
                                };
                                let parts: Vec<&str> = rel.split('/').collect();
                                for part in &parts[..parts.len() - 1] {
                                    acc.push_str(part);
                                    if !self.expanded.contains(&acc) {
                                        visible = false;
                                    }
                                    acc.push('/');
                                }
                                if !visible {
                                    continue;
                                }
                                let leaf = parts[parts.len() - 1];
                                let exp = has_children(f);
                                let open = self.expanded.contains(f);
                                let (row, car) =
                                    tree_item(ui, depth, exp, open, leaf, self.cwd.join("/") == *f);
                                if car {
                                    if !self.expanded.remove(f) {
                                        self.expanded.insert(f.clone());
                                    }
                                } else if row {
                                    self.goto(f.split('/').map(String::from).collect());
                                }
                            }
                        } else {
                            ui.label(RichText::new("Nothing open").color(muted()));
                        }
                    });
                if let Some(p) = open_recent {
                    self.open(p);
                }
            });
    }

    pub(crate) fn panel_details(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, l: &Locals) {
        let has = l.has;
        let rows = &l.rows;
        let sel_size = l.sel_size;
        let sel_count = l.sel_count;
        let single = &l.single;
        let enc_any = l.enc_any;
        // ---- right details
        let archive_bytes = self
            .source
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len());
        let folder_dirs = rows.iter().filter(|r| r.is_dir).count();
        let folder_files = rows.iter().filter(|r| !r.is_dir).count();
        let folder_size: u64 = rows.iter().filter(|r| !r.is_dir).map(|r| r.size).sum();
        egui::Panel::right("details")
            .default_size(246.0)
            .min_size(200.0)
            .max_size(460.0)
            .resizable(true)
            .frame(egui::Frame::new().fill(bg()).stroke(Stroke::NONE).inner_margin(egui::Margin::symmetric(16, 16)))
            .show_inside(ui, |ui| {
                if !has {
                    let recent: Vec<PathBuf> = self.recent.iter().take(8).cloned().collect();
                    let mut open_recent: Option<PathBuf> = None;
                    let (mut want_new, mut want_open) = (false, false);
                    let room = (ui.available_height() - 112.0).max(120.0);
                    egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                        ui.label(RichText::new("Recent archives").size(12.0).strong().color(muted()));
                        ui.add_space(8.0);
                        if recent.is_empty() {
                            ui.label(RichText::new("Archives you open or create will be listed here.").size(12.5).color(muted()));
                        }
                        for r in &recent {
                            let n = r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let ext: String = n.rsplit_once('.').map(|x| x.1.to_uppercase()).unwrap_or_default().chars().take(3).collect();
                            if recent_item(ui, &ext, &n, &r.to_string_lossy()) {
                                open_recent = Some(r.clone());
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        ui.add_space(8.0);
                        let w = ui.available_width();
                        if btn(ui, w, "Open archive", None, bg(), ink(), self.job.is_none()) {
                            want_open = true;
                        }
                        ui.add_space(2.0);
                        if btn(ui, w, "New archive", None, BLUE, Color32::WHITE, self.job.is_none()) {
                            want_new = true;
                        }
                    });
                    if want_new {
                        self.new_archive(vec![]);
                    } else if want_open {
                        self.pick_open(None);
                    } else if let Some(p) = open_recent {
                        self.open(p);
                    }
                    return;
                }
                let room = (ui.available_height() - 156.0).max(120.0);
                egui::ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new("ARCHIVE").size(11.0).strong().color(muted()));
                ui.add_space(8.0);
                let files = self.entries.iter().filter(|e| !e.is_dir).count();
                let folders = self.folders().len();
                let packed: Option<u64> = if has && self.entries.iter().all(|e| e.packed.is_some() || e.is_dir) { Some(self.entries.iter().map(|e| e.packed.unwrap_or(0)).sum()) } else { None };
                let orig: u64 = self.entries.iter().map(|e| e.size).sum();
                let locked = enc_any && self.password.is_empty();
                let fmt = self.path.as_ref().map(|p| archive::kind(p).label(p)).unwrap_or("—".into());
                kv(ui, "Format", fmt, ink());
                if self.legacy_names {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Names").size(12.5).color(muted()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut enc = archive::name_encoding();
                            egui::ComboBox::from_id_salt("name_enc").selected_text(enc.label()).width(150.0).show_ui(ui, |ui| {
                                for e in archive::NameEnc::ALL {
                                    ui.selectable_value(&mut enc, e, e.label());
                                }
                            });
                            if enc != archive::name_encoding() {
                                archive::set_name_encoding(enc);
                                self.name_enc = enc;
                                self.refresh();
                            }
                        });
                    });
                }
                kv(ui, "Contents", if has { format!("{files} files, {folders} folders") } else { "—".into() }, ink());
                kv(ui, "Archive size", archive_bytes.filter(|_| has).map(human).unwrap_or("—".into()), ink());
                let saved = match packed {
                    Some(p) if orig > 0 && !locked => Some((1.0 - p as f32 / orig as f32).clamp(0.0, 1.0)),
                    _ => None,
                };
                kv(ui, "Space saved", saved.map(|s| format!("{:.0}%", s * 100.0)).unwrap_or(if locked { "After password".into() } else { "—".into() }), if saved.is_some() { ink() } else { muted() });
                if let Some(s) = saved {
                    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                    ui.painter().rect_filled(bar, 3.0, soft());
                    ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * s, 6.0)), 3.0, BLUE);
                }
                if has && !enc_any {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Encryption").size(12.5).color(muted()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Label::new(RichText::new("Add password").size(12.5).color(BLUE).underline()).sense(Sense::click())).clicked() {
                                self.in1.clear();
                                self.in2.clear();
                                self.dialog = Dialog::SetPassword;
                            }
                            ui.label(RichText::new("None ·").size(12.5).color(ink()));
                        });
                    });
                } else if has && !locked {
                    kv(ui, "Encryption", "Unlocked".into(), PURPLE);
                }
                if locked {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(lav())
                        .stroke(Stroke::new(1.0, lav_b()))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(18.0, 30.0), Sense::hover());
                                icons::draw(ui.painter(), Icon::Lock, pos2(r.center().x, r.top() + 9.0), 13.0, PURPLE);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(RichText::new("Password protected").strong().size(12.5).color(purple_d()));
                                    if ui.add(egui::Label::new(RichText::new("Enter password").size(12.5).color(PURPLE).underline()).sense(Sense::click())).clicked() {
                                        self.in1.clear();
                                        self.dialog = Dialog::Password(Act::Unlock);
                                    }
                                });
                            });
                        });
                }
                ui.add_space(12.0);
                let (sep, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(sep, 0.0, ln());
                ui.add_space(12.0);
                ui.label(RichText::new("THIS FOLDER").size(11.0).strong().color(muted()));
                ui.add_space(8.0);
                kv(ui, "Items", if has { format!("{folder_dirs} folders, {folder_files} files") } else { "—".into() }, ink());
                kv(ui, "Files size", if has { human(folder_size) } else { "—".into() }, ink());
                ui.add_space(8.0);
                egui::Frame::new().fill(soft()).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if let Some(r) = &single {
                        ui.horizontal(|ui| {
                            let (br, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            if r.is_dir {
                                icons::draw(ui.painter(), Icon::FolderFill, br.center(), 18.0, AMBER);
                            } else {
                                badge(ui.painter(), br.center(), &r.name, false, false);
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(RichText::new(&r.name).strong().size(13.0).color(ink()));
                                ui.label(RichText::new(r.full.replace('/', " / ")).size(11.0).color(muted()));
                            });
                        });
                        ui.add_space(4.0);
                        if !r.is_dir {
                            kv(ui, "Size", human(r.size), ink());
                            let packed = match r.packed {
                                Some(p) if r.size > 0 => format!("{} ({:.0}%)", human(p), (1.0 - p as f64 / r.size as f64).max(0.0) * 100.0),
                                Some(p) => human(p),
                                None => "—".into(),
                            };
                            kv(ui, "Packed", packed, ink());
                        }
                        kv(ui, "Modified", if r.modified.is_empty() { "—".into() } else { r.modified.clone() }, ink());
                        if !r.is_dir {
                            kv(ui, "CRC-32", r.crc.map(|c| format!("{c:08X}")).unwrap_or("—".into()), ink());
                        }
                    } else if sel_count > 1 {
                        ui.label(RichText::new(format!("{sel_count} items selected · {}", human(sel_size))).size(12.5).color(ink()));
                    } else {
                        ui.label(RichText::new("Select a file to see its size, dates and checksum here.").size(12.5).color(muted()));
                    }
                });
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(8.0);
                    let half = (ui.available_width() - 8.0) / 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if btn(ui, half, "Add files", None, bg(), ink(), has) {
                            self.add();
                        }
                        if btn(ui, half, "Test archive", None, bg(), ink(), has) {
                            self.test();
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let small = |t: &str| egui::Button::new(t).min_size(vec2(half, 30.0));
                        if ui.add_enabled(has && sel_count > 0, small("Checksums")).clicked() {
                            self.checksums();
                        }
                        if ui.add_enabled(has, small("Verify…")).clicked() {
                            self.verify_checksum_file();
                        }
                    });
                    ui.add_space(2.0);
                    let w = ui.available_width();
                    if btn(ui, w, "Extract all", None, BLUE, Color32::WHITE, has) {
                        self.extract(false);
                    }
                });
            });
    }
}
