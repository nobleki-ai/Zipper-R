//! The toolbar, the navigation row and the password banner.

use super::Locals;
use crate::*;

impl App {
    pub(crate) fn panel_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, l: &Locals) {
        let has = l.has;
        let sel_count = l.sel_count;
        let dirty = l.dirty;
        // ---- toolbar
        egui::Panel::top("tools")
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let has_sel = has && sel_count > 0;
                    let sep = |ui: &mut egui::Ui| {
                        ui.add_space(6.0);
                        let (r, _) = ui.allocate_exact_size(vec2(1.0, 40.0), Sense::hover());
                        ui.painter().rect_filled(r, 0.0, ln());
                        ui.add_space(6.0);
                    };
                    if tool(ui, Icon::New, BLUE, "New", self.job.is_none()) {
                        self.new_archive(vec![]);
                    }
                    if tool(ui, Icon::Folder, BLUE, "Open", self.job.is_none()) {
                        self.pick_open(None);
                    }
                    if tool(
                        ui,
                        Icon::Add,
                        Color32::from_rgb(79, 70, 229),
                        "Add",
                        self.job.is_none(),
                    ) {
                        self.add();
                    }
                    if tool(ui, Icon::Extract, BLUE, "Extract", has) {
                        self.extract(!self.selected.is_empty());
                    }
                    if tool(ui, Icon::ExtractTo, BLUE, "Extract to…", has) {
                        self.extract(!self.selected.is_empty());
                    }
                    if tool(ui, Icon::Test, Color32::from_rgb(22, 163, 74), "Test", has) {
                        self.test();
                    }
                    if tool(ui, Icon::View, ink(), "View", has_sel) {
                        self.view(ctx);
                    }
                    if tool(
                        ui,
                        Icon::Delete,
                        Color32::from_rgb(220, 38, 38),
                        "Delete",
                        has_sel,
                    ) {
                        self.dialog = Dialog::ConfirmDelete;
                    }
                    sep(ui);
                    if tool(
                        ui,
                        Icon::NewFolder,
                        Color32::from_rgb(234, 88, 12),
                        "New folder",
                        has,
                    ) {
                        self.in1.clear();
                        self.dialog = Dialog::NewFolder;
                    }
                    if tool(ui, Icon::Lock, PURPLE, "Encrypt", has) {
                        self.in1.clear();
                        self.in2.clear();
                        self.dialog = Dialog::SetPassword;
                    }
                    if tool(ui, Icon::Split, ink(), "Split", has) {
                        self.in1 = "10".into();
                        self.dialog = Dialog::Split;
                    }
                    sep(ui);
                    if tool(
                        ui,
                        Icon::Save,
                        if dirty { BLUE } else { ink() },
                        "Save",
                        has && dirty,
                    ) {
                        self.save();
                    }
                    if tool(ui, Icon::SaveAs, ink(), "Save as…", has) {
                        self.dialog = Dialog::SaveAs;
                    }
                    if tool(ui, Icon::Undo, ink(), "Undo", !self.undo.is_empty()) {
                        self.undo_redo(true);
                    }
                    if tool(ui, Icon::Redo, ink(), "Redo", !self.redo.is_empty()) {
                        self.undo_redo(false);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        if tool(ui, Icon::Help, ink(), "Help", true) {
                            self.dialog = Dialog::Help;
                        }
                        if tool(ui, Icon::Gear, ink(), "Settings", true) {
                            self.shell_refresh();
                            self.dialog = Dialog::Settings;
                        }
                    });
                });
            });
    }

    pub(crate) fn panel_nav(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, l: &Locals) {
        let fname = l.fname.clone();
        // ---- nav row
        egui::Panel::top("nav")
            .frame(
                egui::Frame::new()
                    .fill(bg())
                    .stroke(Stroke::new(1.0, ln()))
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    if nav_button(ui, Icon::Back, !self.back.is_empty())
                        && let Some(p) = self.back.pop()
                    {
                        self.fwd.push(std::mem::replace(&mut self.cwd, p));
                    }
                    if nav_button(ui, Icon::Forward, !self.fwd.is_empty())
                        && let Some(p) = self.fwd.pop()
                    {
                        self.back.push(std::mem::replace(&mut self.cwd, p));
                    }
                    if nav_button(
                        ui,
                        Icon::Up,
                        self.cwd.len() > self.base.len() || !self.nested.is_empty(),
                    ) {
                        if self.cwd.len() > self.base.len() {
                            let mut t = self.cwd.clone();
                            t.pop();
                            self.goto(t);
                        } else {
                            self.pop_nested();
                        }
                    }
                    let search_w = 290.0;
                    let crumb_w = (ui.available_width() - search_w - 10.0).max(100.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(crumb_w, 38.0), Sense::hover());
                    ui.painter().rect_filled(rect, 7.0, bg());
                    ui.painter()
                        .rect_stroke(rect, 7.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
                    let mut c = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect.shrink2(vec2(12.0, 0.0)))
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    let mut jump: Option<usize> = None;
                    let root = if self.nested.is_empty() {
                        fname.clone().unwrap_or_else(|| "No archive open".into())
                    } else {
                        self.display_name()
                    };
                    c.set_clip_rect(rect.shrink(1.0));
                    egui::ScrollArea::horizontal()
                        .id_salt("archive_breadcrumb")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .auto_shrink([false, false])
                        .show(&mut c, |c| {
                            c.horizontal(|c| {
                                c.set_height(38.0);
                                let (dr, _) =
                                    c.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                icons::draw(c.painter(), Icon::Doc, dr.center(), 14.0, muted());
                                if c.add(
                                    egui::Label::new(RichText::new(&root).size(13.0).color(ink()))
                                        .extend()
                                        .sense(Sense::click()),
                                )
                                .on_hover_text(&root)
                                .clicked()
                                {
                                    jump = Some(0);
                                }
                                for (i, part) in self.cwd.iter().enumerate() {
                                    let (cr, _) =
                                        c.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                                    icons::draw(
                                        c.painter(),
                                        Icon::Chevron,
                                        cr.center(),
                                        12.0,
                                        muted(),
                                    );
                                    if c.add(
                                        egui::Label::new(
                                            RichText::new(part).size(13.0).color(ink()),
                                        )
                                        .extend()
                                        .sense(Sense::click()),
                                    )
                                    .clicked()
                                    {
                                        jump = Some(i + 1);
                                    }
                                }
                            });
                        });
                    if let Some(n) = jump {
                        let t = self.cwd[..n].to_vec();
                        self.goto(t);
                    }
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Search in archive")
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin {
                                left: 34,
                                right: 8,
                                top: 7,
                                bottom: 7,
                            }),
                    );
                    icons::draw(
                        ui.painter(),
                        Icon::Search,
                        pos2(te.rect.left() + 18.0, te.rect.center().y),
                        14.0,
                        muted(),
                    );
                });
            });
    }

    pub(crate) fn panel_banner(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, l: &Locals) {
        let has = l.has;
        let enc_any = l.enc_any;
        // ---- password banner
        if has && enc_any && self.password.is_empty() && !self.banner_dismissed {
            egui::Panel::top("banner")
                .frame(
                    egui::Frame::new()
                        .fill(lav())
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show_inside(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                        ui.painter().rect_filled(r, 7.0, lav_i());
                        icons::draw(ui.painter(), Icon::Lock, r.center(), 14.0, PURPLE);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("This archive is password-protected.")
                                .strong()
                                .color(purple_d()),
                        );
                        let rest = "You will be asked when you extract or preview files.";
                        ui.label(RichText::new(rest).color(purple_d()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (xr, xresp) =
                                ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                            let c = xr.center();
                            let st = Stroke::new(1.4, PURPLE);
                            ui.painter()
                                .line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], st);
                            ui.painter()
                                .line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], st);
                            if xresp.clicked() {
                                self.banner_dismissed = true;
                            }
                            if btn(
                                ui,
                                128.0,
                                "Enter password",
                                None,
                                PURPLE,
                                Color32::WHITE,
                                true,
                            ) {
                                self.in1.clear();
                                self.dialog = Dialog::Password(Act::Unlock);
                            }
                        });
                    });
                });
        }
    }
}
