//! Colours, theme switching and the small settings file.

use crate::*;

pub(crate) static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(crate) fn dk() -> bool {
    DARK.load(std::sync::atomic::Ordering::Relaxed)
}
pub(crate) fn pick(l: (u8, u8, u8), d: (u8, u8, u8)) -> Color32 {
    let c = if dk() { d } else { l };
    Color32::from_rgb(c.0, c.1, c.2)
}
pub(crate) fn ink() -> Color32 {
    pick((17, 24, 39), (229, 231, 235))
}
pub(crate) fn muted() -> Color32 {
    pick((107, 114, 128), (148, 157, 171))
}
pub(crate) fn ln() -> Color32 {
    pick((229, 231, 235), (50, 58, 72))
}
pub(crate) fn bg() -> Color32 {
    pick((255, 255, 255), (22, 27, 36))
}
pub(crate) fn side() -> Color32 {
    pick((250, 250, 251), (18, 22, 30))
}
pub(crate) fn hilite() -> Color32 {
    pick((219, 234, 254), (30, 50, 92))
}
pub(crate) fn soft() -> Color32 {
    pick((243, 244, 246), (36, 43, 56))
}
pub(crate) fn hov() -> Color32 {
    pick((249, 250, 251), (28, 34, 45))
}
pub(crate) fn dis() -> Color32 {
    pick((190, 190, 190), (86, 94, 108))
}
pub(crate) fn onhi() -> Color32 {
    pick((30, 58, 138), (191, 219, 254))
}
pub(crate) fn soft_fg() -> Color32 {
    pick((75, 85, 99), (190, 198, 210))
}
pub(crate) fn lav() -> Color32 {
    pick((243, 240, 255), (38, 31, 66))
}
pub(crate) fn lav_b() -> Color32 {
    pick((221, 214, 254), (78, 62, 130))
}
pub(crate) fn lav_i() -> Color32 {
    pick((233, 228, 255), (60, 48, 105))
}
pub(crate) fn purple_d() -> Color32 {
    pick((76, 29, 149), (216, 200, 255))
}
pub(crate) const HDR: Color32 = Color32::from_rgb(17, 24, 39);
pub(crate) const BLUE: Color32 = Color32::from_rgb(37, 99, 235);
pub(crate) const AMBER: Color32 = Color32::from_rgb(251, 191, 36);

pub(crate) fn load_setting(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(config_dir()?.join("settings.txt")).ok()?;
    text.lines().find_map(|l| {
        l.trim()
            .strip_prefix(&format!("{key}="))
            .map(|v| v.to_string())
    })
}

pub(crate) fn save_setting(key: &str, value: &str) {
    let Some(d) = config_dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let old = std::fs::read_to_string(d.join("settings.txt")).unwrap_or_default();
    let mut lines: Vec<String> = old
        .lines()
        .filter(|l| !l.trim().starts_with(&format!("{key}=")))
        .map(String::from)
        .collect();
    lines.push(format!("{key}={value}"));
    let _ = std::fs::write(d.join("settings.txt"), lines.join("\n") + "\n");
}

pub(crate) fn load_dark() -> bool {
    load_setting("dark").as_deref() == Some("1")
}

pub(crate) fn save_dark(on: bool) {
    save_setting("dark", if on { "1" } else { "0" });
}

pub(crate) fn apply_theme(ctx: &egui::Context) {
    let mut v = if dk() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, ln());
    v.panel_fill = bg();
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 30.0;
    });
}

pub(crate) const PURPLE: Color32 = Color32::from_rgb(109, 40, 217);

pub(crate) const RED: Color32 = Color32::from_rgb(200, 40, 40);
