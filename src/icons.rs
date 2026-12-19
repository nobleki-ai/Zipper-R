//! Small hand-drawn line icons (24x24 grid centred on 0,0).
use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Add,
    New,
    Extract,
    ExtractTo,
    Test,
    View,
    Delete,
    Lock,
    Split,
    Gear,
    Help,
    Monitor,
    Doc,
    Download,
    Folder,
    FolderFill,
    NewFolder,
    Save,
    SaveAs,
    Undo,
    Redo,
    Back,
    Forward,
    Up,
    Chevron,
    Search,
}

pub fn draw(p: &Painter, icon: Icon, c: Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    let st = Stroke::new((1.5 * s).max(1.1), color);
    let pt = |x: f32, y: f32| c + vec2(x, y) * s;
    let line = |pts: &[(f32, f32)], closed: bool| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(x, y)).collect();
        p.add(if closed {
            Shape::closed_line(v, st)
        } else {
            Shape::line(v, st)
        });
    };
    let circle = |x: f32, y: f32, r: f32| {
        p.circle_stroke(pt(x, y), r * s, st);
    };
    match icon {
        Icon::New => {
            line(
                &[
                    (-7.0, -10.0),
                    (2.0, -10.0),
                    (7.0, -5.0),
                    (7.0, 10.0),
                    (-7.0, 10.0),
                ],
                true,
            );
            line(&[(2.0, -10.0), (2.0, -5.0), (7.0, -5.0)], false);
            line(&[(-3.0, 2.0), (3.0, 2.0)], false);
            line(&[(0.0, -1.0), (0.0, 5.0)], false);
        }
        Icon::Add => {
            circle(0.0, 0.0, 10.0);
            line(&[(-5.0, 0.0), (5.0, 0.0)], false);
            line(&[(0.0, -5.0), (0.0, 5.0)], false);
        }
        Icon::Extract | Icon::Download => {
            line(&[(0.0, -9.0), (0.0, 3.0)], false);
            line(&[(-5.0, -2.0), (0.0, 3.0), (5.0, -2.0)], false);
            line(&[(-9.0, 3.0), (-9.0, 9.0), (9.0, 9.0), (9.0, 3.0)], false);
        }
        Icon::ExtractTo => {
            line(
                &[
                    (-10.0, -7.0),
                    (-10.0, 9.0),
                    (10.0, 9.0),
                    (10.0, -4.0),
                    (1.0, -4.0),
                    (-1.0, -7.0),
                ],
                true,
            );
            line(&[(0.0, -1.0), (0.0, 6.0)], false);
            line(&[(-3.0, 3.5), (0.0, 6.5), (3.0, 3.5)], false);
        }
        Icon::Test => {
            line(
                &[
                    (0.0, -10.0),
                    (9.0, -6.0),
                    (9.0, 2.0),
                    (0.0, 10.0),
                    (-9.0, 2.0),
                    (-9.0, -6.0),
                ],
                true,
            );
            line(&[(-4.0, 0.0), (-1.0, 3.0), (4.5, -3.0)], false);
        }
        Icon::View => {
            line(
                &[
                    (-11.0, 0.0),
                    (-6.0, -5.0),
                    (0.0, -7.0),
                    (6.0, -5.0),
                    (11.0, 0.0),
                    (6.0, 5.0),
                    (0.0, 7.0),
                    (-6.0, 5.0),
                ],
                true,
            );
            circle(0.0, 0.0, 3.0);
        }
        Icon::Delete => {
            line(&[(-9.0, -6.0), (9.0, -6.0)], false);
            line(
                &[(-3.0, -6.0), (-3.0, -9.0), (3.0, -9.0), (3.0, -6.0)],
                false,
            );
            line(
                &[(-7.0, -6.0), (-6.0, 10.0), (6.0, 10.0), (7.0, -6.0)],
                false,
            );
            line(&[(-2.5, -2.0), (-2.5, 6.0)], false);
            line(&[(2.5, -2.0), (2.5, 6.0)], false);
        }
        Icon::Lock => {
            line(
                &[(-8.0, -1.0), (8.0, -1.0), (8.0, 10.0), (-8.0, 10.0)],
                true,
            );
            line(
                &[
                    (-5.0, -1.0),
                    (-5.0, -6.0),
                    (-2.5, -9.0),
                    (2.5, -9.0),
                    (5.0, -6.0),
                    (5.0, -1.0),
                ],
                false,
            );
        }
        Icon::Split => {
            line(
                &[(-10.0, -9.0), (-1.5, -9.0), (-1.5, 9.0), (-10.0, 9.0)],
                true,
            );
            line(&[(1.5, -9.0), (10.0, -9.0), (10.0, 9.0), (1.5, 9.0)], true);
        }
        Icon::Gear => {
            circle(0.0, 0.0, 3.5);
            circle(0.0, 0.0, 7.5);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = a.sin_cos();
                line(&[(cs * 7.5, sn * 7.5), (cs * 10.5, sn * 10.5)], false);
            }
        }
        Icon::Help => {
            circle(0.0, 0.0, 10.0);
            line(
                &[
                    (-3.5, -3.5),
                    (-3.0, -5.5),
                    (0.0, -6.5),
                    (3.0, -5.5),
                    (3.5, -2.5),
                    (0.0, 0.5),
                    (0.0, 2.5),
                ],
                false,
            );
            p.circle_filled(pt(0.0, 6.0), 1.1 * s.max(0.8), color);
        }
        Icon::Monitor => {
            line(
                &[(-10.0, -8.0), (10.0, -8.0), (10.0, 4.0), (-10.0, 4.0)],
                true,
            );
            line(&[(-4.0, 9.0), (4.0, 9.0)], false);
            line(&[(0.0, 4.0), (0.0, 9.0)], false);
        }
        Icon::Doc => {
            line(
                &[
                    (-6.0, -10.0),
                    (3.0, -10.0),
                    (7.0, -6.0),
                    (7.0, 10.0),
                    (-6.0, 10.0),
                ],
                true,
            );
            line(&[(3.0, -10.0), (3.0, -6.0), (7.0, -6.0)], false);
        }
        Icon::Folder => {
            line(
                &[
                    (-10.0, -7.0),
                    (-10.0, 8.0),
                    (10.0, 8.0),
                    (10.0, -4.0),
                    (1.0, -4.0),
                    (-1.0, -7.0),
                ],
                true,
            );
        }
        Icon::FolderFill => {
            p.rect_filled(
                eframe::egui::Rect::from_min_max(pt(-10.0, -4.0), pt(10.0, 8.0)),
                2.0 * s,
                color,
            );
            p.rect_filled(
                eframe::egui::Rect::from_min_max(pt(-10.0, -8.0), pt(-1.0, -3.0)),
                1.5 * s,
                color,
            );
        }
        Icon::NewFolder => {
            line(
                &[
                    (-10.0, -7.0),
                    (-10.0, 8.0),
                    (10.0, 8.0),
                    (10.0, -4.0),
                    (1.0, -4.0),
                    (-1.0, -7.0),
                ],
                true,
            );
            line(&[(0.0, -1.0), (0.0, 5.0)], false);
            line(&[(-3.0, 2.0), (3.0, 2.0)], false);
        }
        Icon::Save | Icon::SaveAs => {
            line(
                &[
                    (-9.0, -9.0),
                    (5.0, -9.0),
                    (9.0, -5.0),
                    (9.0, 9.0),
                    (-9.0, 9.0),
                ],
                true,
            );
            line(
                &[(-4.0, -9.0), (-4.0, -4.0), (3.0, -4.0), (3.0, -9.0)],
                false,
            );
            line(&[(-5.0, 9.0), (-5.0, 2.0), (5.0, 2.0), (5.0, 9.0)], false);
            if matches!(icon, Icon::SaveAs) {
                p.rect_filled(
                    eframe::egui::Rect::from_center_size(pt(8.0, 8.0), vec2(9.0 * s, 9.0 * s)),
                    0.0,
                    p.ctx().global_style().visuals.panel_fill,
                );
                line(&[(4.0, 8.0), (12.0, 8.0)], false);
                line(&[(8.0, 4.0), (8.0, 12.0)], false);
            }
        }
        Icon::Undo | Icon::Redo => {
            let m = if matches!(icon, Icon::Undo) {
                1.0
            } else {
                -1.0
            };
            line(
                &[(m * -4.0, -8.0), (m * -9.0, -3.0), (m * -4.0, 2.0)],
                false,
            );
            line(
                &[
                    (m * -9.0, -3.0),
                    (m * 2.0, -3.0),
                    (m * 8.0, 1.0),
                    (m * 8.0, 5.0),
                    (m * 3.0, 8.0),
                    (m * -3.0, 8.0),
                ],
                false,
            );
        }
        Icon::Back => line(&[(3.0, -7.0), (-4.0, 0.0), (3.0, 7.0)], false),
        Icon::Forward => line(&[(-3.0, -7.0), (4.0, 0.0), (-3.0, 7.0)], false),
        Icon::Up => {
            line(&[(0.0, 8.0), (0.0, -8.0)], false);
            line(&[(-6.0, -2.0), (0.0, -8.0), (6.0, -2.0)], false);
        }
        Icon::Chevron => line(&[(-2.5, -5.0), (2.5, 0.0), (-2.5, 5.0)], false),
        Icon::Search => {
            circle(-2.0, -2.0, 7.0);
            line(&[(3.0, 3.0), (9.0, 9.0)], false);
        }
    }
    let _ = pos2(0.0, 0.0);
}
