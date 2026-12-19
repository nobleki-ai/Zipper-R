//! Small drawing helpers used by the panels.

use crate::*;

pub(crate) fn tool(
    ui: &mut egui::Ui,
    icon: Icon,
    color: Color32,
    label: &str,
    enabled: bool,
) -> bool {
    let width = ((ui.ctx().content_rect().width() - 150.0) / 16.0).clamp(64.0, 74.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 66.0), Sense::click());
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, soft());
    }
    let c = if enabled { color } else { dis() };
    icons::draw(
        ui.painter(),
        icon,
        pos2(rect.center().x, rect.top() + 22.0),
        25.0,
        c,
    );
    ui.painter().text(
        pos2(rect.center().x, rect.top() + 52.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        if enabled { ink() } else { dis() },
    );
    enabled && resp.clicked()
}

pub(crate) fn btn(
    ui: &mut egui::Ui,
    w: f32,
    text: &str,
    icon: Option<Icon>,
    fill: Color32,
    fg: Color32,
    enabled: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
    let f = if enabled {
        fill
    } else {
        fill.gamma_multiply(0.5)
    };
    ui.painter().rect_filled(rect, 8.0, f);
    if fill == bg() {
        ui.painter()
            .rect_stroke(rect, 8.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
    }
    let fg = if enabled { fg } else { fg.gamma_multiply(0.55) };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(14.5), fg);
    let iw = if icon.is_some() { 24.0 } else { 0.0 };
    let x0 = rect.center().x - (galley.size().x + iw) / 2.0;
    if let Some(i) = icon {
        icons::draw(ui.painter(), i, pos2(x0 + 8.0, rect.center().y), 15.0, fg);
    }
    ui.painter().galley(
        pos2(x0 + iw, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    enabled && resp.clicked()
}

pub(crate) fn nav_button(ui: &mut egui::Ui, icon: Icon, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::click());
    ui.painter().rect_filled(rect, 7.0, bg());
    ui.painter()
        .rect_stroke(rect, 7.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
    icons::draw(
        ui.painter(),
        icon,
        rect.center(),
        17.0,
        if enabled { ink() } else { dis() },
    );
    enabled && resp.clicked()
}

pub(crate) fn badge(p: &egui::Painter, c: egui::Pos2, name: &str, selected: bool, big: bool) {
    let ext = name
        .rsplit_once('.')
        .map(|x| x.1.to_lowercase())
        .unwrap_or_default();
    let (label, bg, fg): (String, Color32, Color32) = match ext.as_str() {
        "py" => (
            "PY".into(),
            Color32::from_rgb(254, 243, 199),
            Color32::from_rgb(180, 83, 9),
        ),
        "cmd" | "bat" | "sh" | "ps1" => ("CMD".into(), ln(), soft_fg()),
        "exe" | "msi" | "dll" => ("EXE".into(), hilite(), BLUE),
        "" => ("—".into(), soft(), muted()),
        e => (
            e.chars().take(3).collect::<String>().to_uppercase(),
            soft(),
            soft_fg(),
        ),
    };
    let (bg, fg) = if selected && label == "EXE" || big {
        (BLUE, Color32::WHITE)
    } else {
        (bg, fg)
    };
    let size = if big {
        vec2(40.0, 40.0)
    } else {
        vec2(30.0, 19.0)
    };
    p.rect_filled(
        Rect::from_center_size(c, size),
        if big { 8.0 } else { 4.0 },
        bg,
    );
    p.text(
        c,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(if big { 11.0 } else { 9.5 }),
        fg,
    );
}

pub(crate) fn caret(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    let pts = if open {
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(4.0, -2.0),
            c + vec2(0.0, 3.0),
        ]
    } else {
        vec![
            c + vec2(-2.0, -4.0),
            c + vec2(3.0, 0.0),
            c + vec2(-2.0, 4.0),
        ]
    };
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Folder-tree row. Returns (row clicked, caret clicked).
pub(crate) fn tree_item(
    ui: &mut egui::Ui,
    depth: usize,
    expandable: bool,
    open: bool,
    text: &str,
    active: bool,
) -> (bool, bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if active {
        ui.painter().rect_filled(rect, 8.0, hilite());
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, soft());
    }
    let col = if active { onhi() } else { ink() };
    let x0 = rect.left() + 10.0 + depth as f32 * 16.0;
    let cy = rect.center().y;
    let caret_rect = Rect::from_center_size(pos2(x0 + 4.0, cy), vec2(18.0, 24.0));
    if expandable {
        caret(
            ui.painter(),
            pos2(x0 + 4.0, cy),
            open,
            if active { BLUE } else { muted() },
        );
    }
    icons::draw(
        ui.painter(),
        Icon::Folder,
        pos2(x0 + 26.0, cy),
        15.0,
        if active { BLUE } else { muted() },
    );
    ui.painter().text(
        pos2(x0 + 42.0, cy),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.5),
        col,
    );
    let caret_hit = expandable
        && resp.clicked()
        && ui
            .input(|i| i.pointer.interact_pos())
            .map(|p| caret_rect.contains(p))
            .unwrap_or(false);
    (resp.clicked() && !caret_hit, caret_hit)
}

pub(crate) fn side_item(ui: &mut egui::Ui, icon: Icon, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, soft());
    }
    icons::draw(
        ui.painter(),
        icon,
        pos2(rect.left() + 18.0, rect.center().y),
        15.0,
        muted(),
    );
    ui.painter().text(
        pos2(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.5),
        ink(),
    );
    resp.clicked()
}

pub(crate) fn undo_redo_pair(ui: &mut egui::Ui, can_undo: bool, can_redo: bool) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(46.0, 66.0), Sense::hover());
    let mut out = (false, false);
    for (i, (icon, en)) in [(Icon::Undo, can_undo), (Icon::Redo, can_redo)]
        .into_iter()
        .enumerate()
    {
        let r = Rect::from_min_size(
            pos2(rect.left() + 6.0, rect.top() + 3.0 + i as f32 * 31.0),
            vec2(34.0, 29.0),
        );
        let resp = ui.interact(r, ui.id().with(("ur", i)), Sense::click());
        ui.painter().rect_filled(r, 6.0, bg());
        ui.painter()
            .rect_stroke(r, 6.0, Stroke::new(1.0, ln()), StrokeKind::Inside);
        icons::draw(
            ui.painter(),
            icon,
            r.center(),
            13.0,
            if en { ink() } else { dis() },
        );
        if en && resp.clicked() {
            if i == 0 { out.0 = true } else { out.1 = true }
        }
    }
    out
}

/// Fits `text` into `max_w` pixels, ending with "…" when it had to be cut.
pub(crate) fn ellipsize(ui: &egui::Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&cand) <= max_w {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    chars[..lo]
        .iter()
        .collect::<String>()
        .trim_end()
        .to_string()
        + "…"
}

pub(crate) fn recent_item(ui: &mut egui::Ui, label: &str, text: &str, full: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, soft());
    }
    let b = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(26.0, 16.0));
    ui.painter().rect_filled(b, 4.0, hilite());
    ui.painter().text(
        b.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.0),
        BLUE,
    );
    let font = FontId::proportional(13.5);
    let shown = ellipsize(ui, text, &font, (rect.right() - 6.0) - (rect.left() + 48.0));
    ui.painter().text(
        pos2(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        ink(),
    );
    resp.on_hover_text(full).clicked()
}

pub(crate) fn kv(ui: &mut egui::Ui, k: &str, v: String, c: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).size(12.5).color(muted()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(v).size(12.5).color(c))
        });
    });
}

pub(crate) fn caret_sort(p: &egui::Painter, c: egui::Pos2, asc: bool) {
    let pts = if asc {
        vec![c + vec2(-4.0, 2.5), c + vec2(4.0, 2.5), c + vec2(0.0, -3.5)]
    } else {
        vec![
            c + vec2(-4.0, -2.5),
            c + vec2(4.0, -2.5),
            c + vec2(0.0, 3.5),
        ]
    };
    p.add(egui::Shape::convex_polygon(pts, BLUE, Stroke::NONE));
}
