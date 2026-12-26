//! The Zipper-R icon and logo, drawn from a handful of rounded rectangles: a blue rounded square
//! with a white zip fastener (slider, pull tab with a hole, and interlocking teeth).
//!
//! One list of shapes feeds both the picture drawn at any size (window icon, Windows `.ico`,
//! macOS and Linux icons, the logo in the title bar) and the vector `logo.svg`, so they always match.
//! `zipper-r --write-icon`, `--write-ico` and `--write-svg` (used by `scripts/make-assets.*` and the
//! release workflow) write the files.

/// Drawing space is 64 x 64 units.
const SPACE: f32 = 64.0;

#[derive(Clone, Copy)]
struct Rr {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: [u8; 3],
    alpha: f32,
}

const BLUE_TOP: [u8; 3] = [86, 156, 255];
const BLUE_BOTTOM: [u8; 3] = [24, 72, 214];
const BLUE_MID: [u8; 3] = [45, 108, 235];
const WHITE: [u8; 3] = [255, 255, 255];

const fn rr(x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 3], alpha: f32) -> Rr {
    Rr {
        x,
        y,
        w,
        h,
        r,
        color,
        alpha,
    }
}

/// The rounded square the icon sits on (filled with the blue gradient).
const BASE: Rr = rr(3.0, 3.0, 58.0, 58.0, 14.0, BLUE_MID, 1.0);

/// Everything drawn on top of the base, back to front.
fn shapes() -> Vec<Rr> {
    let mut v = vec![
        // soft light across the top
        rr(5.0, 4.5, 54.0, 22.0, 12.0, WHITE, 0.07),
        // slider body and pull tab
        rr(24.0, 9.0, 16.0, 13.0, 4.5, WHITE, 1.0),
        rr(27.0, 20.0, 10.0, 14.0, 3.5, WHITE, 1.0),
        // the hole in the pull tab and the slot in the slider
        rr(30.2, 24.0, 3.6, 6.0, 1.8, BLUE_MID, 1.0),
        rr(28.6, 12.5, 6.8, 5.0, 2.0, BLUE_MID, 1.0),
    ];
    // interlocking teeth: left, right, left, ...
    for i in 0..6 {
        let y = 36.5 + i as f32 * 3.9;
        let x = if i % 2 == 0 { 23.0 } else { 32.5 };
        v.push(rr(x, y, 8.5, 2.9, 1.2, WHITE, 1.0));
    }
    v
}

/// Signed distance to a rounded rectangle (negative inside).
fn sdf(s: &Rr, px: f32, py: f32) -> f32 {
    let (cx, cy) = (s.x + s.w / 2.0, s.y + s.h / 2.0);
    let (hx, hy) = (s.w / 2.0 - s.r, s.h / 2.0 - s.r);
    let (dx, dy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    outside + dx.max(dy).min(0.0) - s.r
}

fn lerp(a: [u8; 3], b: [u8; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] as f32 + (b[i] as f32 - a[i] as f32) * t)
}

/// The colour (straight, 0..255) and coverage (0..1) at one point of the 64 x 64 space.
fn sample(px: f32, py: f32, shapes: &[Rr]) -> ([f32; 3], f32) {
    if sdf(&BASE, px, py) > 0.0 {
        return ([0.0; 3], 0.0);
    }
    // gradient from the light blue at the top to the deep blue at the bottom, slightly diagonal
    let t = ((py - 3.0) / 58.0 * 0.85 + (px - 3.0) / 58.0 * 0.15).clamp(0.0, 1.0);
    let mut c = lerp(BLUE_TOP, BLUE_BOTTOM, t);
    for s in shapes {
        if sdf(s, px, py) <= 0.0 {
            let k = s.alpha;
            c = [0, 1, 2].map(|i| c[i] * (1.0 - k) + s.color[i] as f32 * k);
        }
    }
    (c, 1.0)
}

/// The icon as `n` x `n` RGBA pixels (straight alpha), smoothed by 4 x 4 samples per pixel.
pub fn rgba(n: usize) -> Vec<u8> {
    let shapes = shapes();
    let scale = SPACE / n as f32;
    let mut out = vec![0u8; n * n * 4];
    const S: usize = 4;
    for y in 0..n {
        for x in 0..n {
            let (mut acc, mut cover) = ([0.0f32; 3], 0.0f32);
            for sy in 0..S {
                for sx in 0..S {
                    let px = (x as f32 + (sx as f32 + 0.5) / S as f32) * scale;
                    let py = (y as f32 + (sy as f32 + 0.5) / S as f32) * scale;
                    let (c, a) = sample(px, py, &shapes);
                    for i in 0..3 {
                        acc[i] += c[i] * a;
                    }
                    cover += a;
                }
            }
            let i = (y * n + x) * 4;
            if cover > 0.0 {
                for k in 0..3 {
                    out[i + k] = (acc[k] / cover).round().clamp(0.0, 255.0) as u8;
                }
                out[i + 3] = (cover / (S * S) as f32 * 255.0).round() as u8;
            }
        }
    }
    out
}

pub fn png(n: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    image::RgbaImage::from_raw(n as u32, n as u32, rgba(n))
        .ok_or("icon size")?
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// A Windows `.ico` holding the icon at 16, 24, 32, 48, 64, 128 and 256 pixels (PNG-compressed).
pub fn ico() -> Result<Vec<u8>, String> {
    let sizes = [16usize, 24, 32, 48, 64, 128, 256];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|s| png(*s)).collect::<Result<_, _>>()?;
    let mut out = vec![0, 0, 1, 0];
    out.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len();
    for (s, p) in sizes.iter().zip(&pngs) {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        out.extend([dim, dim, 0, 0]);
        out.extend(1u16.to_le_bytes()); // planes
        out.extend(32u16.to_le_bytes()); // bits per pixel
        out.extend((p.len() as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += p.len();
    }
    for p in pngs {
        out.extend(p);
    }
    Ok(out)
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The icon as an SVG group sized for a 64 x 64 box.
fn svg_icon() -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"url(#zr-bg)\"/>\n",
        BASE.x, BASE.y, BASE.w, BASE.h, BASE.r
    ));
    for r in shapes() {
        let opacity = if r.alpha < 1.0 {
            format!(" fill-opacity=\"{}\"", r.alpha)
        } else {
            String::new()
        };
        s.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"{opacity}/>\n",
            r.x,
            r.y,
            r.w,
            r.h,
            r.r,
            hex(r.color)
        ));
    }
    s
}

/// `logo.svg`: the icon and the name "Zipper-R" side by side.
pub fn svg() -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 340 72\" width=\"340\" height=\"72\" role=\"img\" aria-label=\"Zipper-R\">\n\
<title>Zipper-R</title>\n\
<defs><linearGradient id=\"zr-bg\" x1=\"0.12\" y1=\"0\" x2=\"0.3\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs>\n\
<g transform=\"translate(2 4)\">\n{}</g>\n\
<text x=\"84\" y=\"48\" font-family=\"'Segoe UI','Helvetica Neue',Helvetica,Arial,sans-serif\" font-size=\"40\" font-weight=\"700\" fill=\"#0f172a\">Zipper<tspan fill=\"#2563eb\">-R</tspan></text>\n\
</svg>\n",
        hex(BLUE_TOP),
        hex(BLUE_BOTTOM),
        svg_icon()
    )
}

/// The icon alone as SVG (for places that want a square picture).
pub fn svg_square() -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\" width=\"256\" height=\"256\" role=\"img\" aria-label=\"Zipper-R\">\n\
<defs><linearGradient id=\"zr-bg\" x1=\"0.12\" y1=\"0\" x2=\"0.3\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs>\n{}</svg>\n",
        hex(BLUE_TOP),
        hex(BLUE_BOTTOM),
        svg_icon()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalized_line_endings(text: &str) -> String {
        text.replace("\r\n", "\n").replace('\r', "\n")
    }

    fn px(rgba: &[u8], n: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * n + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    #[test]
    fn the_icon_is_a_rounded_square_with_a_white_zipper() {
        let n = 128;
        let img = rgba(n);
        assert_eq!(img.len(), n * n * 4);
        assert_eq!(px(&img, n, 0, 0)[3], 0, "corners are transparent (rounded)");
        assert_eq!(px(&img, n, n - 1, n - 1)[3], 0);
        let top = px(&img, n, 20, 20);
        let bottom = px(&img, n, 20, n - 22);
        assert_eq!((top[3], bottom[3]), (255, 255), "the square is solid");
        assert!(
            top[2] > bottom[2] || top[0] > bottom[0],
            "lighter at the top than at the bottom: {top:?} {bottom:?}"
        );
        assert!(top[2] > 200 && top[0] < 140, "blue: {top:?}");
        // the slider is white, the slot in it is blue again
        let slider = px(&img, n, n / 2 - 5, 11 * n / 64);
        assert!(
            slider[0] > 240 && slider[1] > 240 && slider[2] > 240,
            "{slider:?}"
        );
        let slot = px(&img, n, n / 2, 15 * n / 64);
        assert!(slot[0] < 100 && slot[2] > 200, "{slot:?}");
        // edges are smoothed: some pixels are partly transparent
        assert!(img.chunks(4).any(|p| p[3] > 0 && p[3] < 255));
    }

    #[test]
    fn every_size_can_be_drawn() {
        for n in [16, 24, 32, 48, 64, 256] {
            let img = rgba(n);
            assert_eq!(img.len(), n * n * 4);
            assert!(
                img.chunks(4).filter(|p| p[3] == 255).count() > n * n / 2,
                "{n}"
            );
        }
    }

    #[test]
    fn the_ico_file_holds_seven_decodable_pictures() {
        let ico = ico().unwrap();
        assert_eq!(&ico[..4], &[0, 0, 1, 0], "icon file header");
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 7);
        let mut seen = vec![];
        for e in 0..7 {
            let at = 6 + e * 16;
            let w = if ico[at] == 0 { 256 } else { ico[at] as u32 };
            let size = u32::from_le_bytes(ico[at + 8..at + 12].try_into().unwrap()) as usize;
            let off = u32::from_le_bytes(ico[at + 12..at + 16].try_into().unwrap()) as usize;
            let img =
                image::load_from_memory_with_format(&ico[off..off + size], image::ImageFormat::Png)
                    .unwrap();
            assert_eq!(img.width(), w, "entry {e}");
            seen.push(w);
        }
        assert_eq!(seen, [16, 24, 32, 48, 64, 128, 256]);
    }

    #[test]
    fn the_svg_logo_matches_the_drawing() {
        let svg = svg();
        assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"));
        assert!(svg.contains("Zipper") && svg.contains("-R"));
        assert_eq!(
            svg.matches("<rect").count(),
            1 + shapes().len(),
            "the base and every shape"
        );
        assert!(svg_square().contains("viewBox=\"0 0 64 64\""));
        // well-formed enough: every opened tag is closed
        assert_eq!(svg.matches("<g ").count(), svg.matches("</g>").count());
        assert!(!svg.contains("NaN"));
    }

    #[test]
    fn png_output_is_a_png() {
        let p = png(32).unwrap();
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn the_files_in_assets_match_the_drawing() {
        // If this fails, run scripts/make-assets (it redraws assets/ from this file).
        assert_eq!(
            normalized_line_endings(include_str!("../assets/logo.svg")),
            normalized_line_endings(&svg())
        );
        assert_eq!(
            normalized_line_endings(include_str!("../assets/icon.svg")),
            normalized_line_endings(&svg_square())
        );
        let file = include_bytes!("../assets/zipper-r.ico");
        assert_eq!(u16::from_le_bytes([file[4], file[5]]), 7);
        let last = 6 + 6 * 16; // the 256 px entry
        let size = u32::from_le_bytes(file[last + 8..last + 12].try_into().unwrap()) as usize;
        let off = u32::from_le_bytes(file[last + 12..last + 16].try_into().unwrap()) as usize;
        let img =
            image::load_from_memory_with_format(&file[off..off + size], image::ImageFormat::Png)
                .unwrap()
                .to_rgba8();
        assert_eq!(
            img.into_raw(),
            rgba(256),
            "assets/zipper-r.ico shows the current icon"
        );
        let png512 = image::load_from_memory(include_bytes!("../assets/icon-512.png"))
            .unwrap()
            .to_rgba8();
        assert_eq!(png512.into_raw(), rgba(512));
    }
}
