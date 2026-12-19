//! What the preview window can show: colored text, a hex dump, the first page of a PDF.

use eframe::egui::{Color32, FontId, text::LayoutJob, text::TextFormat};

/// Which kind of preview a file gets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    CLike,
    Hash,
    Markup,
    Json,
    Markdown,
    Plain,
}

pub fn lang_for(ext: &str) -> Lang {
    match ext {
        "rs" | "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" | "cs" | "java" | "js" | "mjs" | "ts"
        | "tsx" | "jsx" | "go" | "swift" | "kt" | "php" | "css" | "scss" | "sql" => Lang::CLike,
        "py" | "sh" | "bash" | "zsh" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "rb"
        | "ps1" | "pl" | "mk" | "dockerfile" | "gitignore" | "properties" => Lang::Hash,
        "html" | "htm" | "xml" | "svg" | "xaml" | "csproj" | "plist" | "xhtml" | "config" => {
            Lang::Markup
        }
        "json" | "jsonc" | "geojson" => Lang::Json,
        "md" | "markdown" => Lang::Markdown,
        _ => Lang::Plain,
    }
}

const KEYWORDS: &[&str] = &[
    "fn",
    "let",
    "mut",
    "pub",
    "use",
    "mod",
    "struct",
    "enum",
    "impl",
    "trait",
    "match",
    "if",
    "else",
    "for",
    "while",
    "loop",
    "return",
    "break",
    "continue",
    "const",
    "static",
    "async",
    "await",
    "move",
    "where",
    "type",
    "as",
    "in",
    "ref",
    "self",
    "Self",
    "super",
    "crate",
    "unsafe",
    "dyn",
    "function",
    "var",
    "class",
    "new",
    "this",
    "import",
    "export",
    "from",
    "default",
    "extends",
    "implements",
    "interface",
    "package",
    "public",
    "private",
    "protected",
    "void",
    "int",
    "float",
    "double",
    "char",
    "bool",
    "long",
    "short",
    "unsigned",
    "signed",
    "namespace",
    "using",
    "try",
    "catch",
    "finally",
    "throw",
    "throws",
    "switch",
    "case",
    "do",
    "typeof",
    "instanceof",
    "null",
    "nil",
    "None",
    "true",
    "false",
    "True",
    "False",
    "def",
    "elif",
    "lambda",
    "pass",
    "yield",
    "with",
    "global",
    "not",
    "and",
    "or",
    "is",
    "del",
    "raise",
    "except",
    "fi",
    "then",
    "esac",
    "done",
    "echo",
    "select",
    "from",
    "where",
    "insert",
    "update",
    "delete",
    "create",
    "table",
    "func",
    "go",
    "defer",
    "chan",
    "range",
    "map",
    "string",
    "override",
    "final",
    "abstract",
    "virtual",
    "operator",
    "template",
    "typename",
    "inline",
    "extern",
    "volatile",
];

#[derive(Clone, Copy, PartialEq)]
enum Tok {
    Plain,
    Comment,
    Str,
    Num,
    Keyword,
    Tag,
}

fn color(t: Tok, dark: bool) -> Color32 {
    match (t, dark) {
        (Tok::Plain, true) => Color32::from_rgb(212, 212, 212),
        (Tok::Plain, false) => Color32::from_rgb(36, 41, 47),
        (Tok::Comment, true) => Color32::from_rgb(106, 153, 85),
        (Tok::Comment, false) => Color32::from_rgb(87, 130, 70),
        (Tok::Str, true) => Color32::from_rgb(206, 145, 120),
        (Tok::Str, false) => Color32::from_rgb(163, 21, 21),
        (Tok::Num, true) => Color32::from_rgb(181, 206, 168),
        (Tok::Num, false) => Color32::from_rgb(9, 134, 88),
        (Tok::Keyword, true) => Color32::from_rgb(86, 156, 214),
        (Tok::Keyword, false) => Color32::from_rgb(0, 0, 255),
        (Tok::Tag, true) => Color32::from_rgb(78, 201, 176),
        (Tok::Tag, false) => Color32::from_rgb(128, 0, 128),
    }
}

/// Splits `text` into (kind, byte range) runs for the language.
fn tokenize(text: &str, lang: Lang) -> Vec<(Tok, usize, usize)> {
    let b = text.as_bytes();
    let mut out: Vec<(Tok, usize, usize)> = vec![];
    let mut i = 0;
    let push = |t: Tok, s: usize, e: usize, out: &mut Vec<(Tok, usize, usize)>| {
        if e > s {
            match out.last_mut() {
                Some(l) if l.0 == t && l.2 == s => l.2 = e,
                _ => out.push((t, s, e)),
            }
        }
    };
    let starts = |i: usize, s: &str| text[i..].starts_with(s);
    while i < b.len() {
        let c = b[i];
        // Line starts for markdown headings
        if lang == Lang::Markdown && (i == 0 || b[i - 1] == b'\n') && (c == b'#' || c == b'>') {
            let end = text[i..].find('\n').map_or(b.len(), |n| i + n);
            push(Tok::Keyword, i, end, &mut out);
            i = end;
            continue;
        }
        if lang == Lang::Markup {
            if starts(i, "<!--") {
                let end = text[i..].find("-->").map_or(b.len(), |n| i + n + 3);
                push(Tok::Comment, i, end, &mut out);
                i = end;
                continue;
            }
            if c == b'<' {
                let end = text[i..].find('>').map_or(b.len(), |n| i + n + 1);
                // the tag, with quoted attribute values shown as strings
                let mut j = i;
                while j < end {
                    if b[j] == b'"' || b[j] == b'\'' {
                        let q = b[j];
                        let close = text[j + 1..end]
                            .find(q as char)
                            .map_or(end, |n| j + 1 + n + 1);
                        push(Tok::Str, j, close, &mut out);
                        j = close;
                    } else {
                        let next = text[j..end].find(['"', '\'']).map_or(end, |n| j + n);
                        push(Tok::Tag, j, next, &mut out);
                        j = next;
                    }
                }
                i = end;
                continue;
            }
        }
        if lang == Lang::CLike || lang == Lang::Json {
            if lang == Lang::CLike && starts(i, "//") {
                let end = text[i..].find('\n').map_or(b.len(), |n| i + n);
                push(Tok::Comment, i, end, &mut out);
                i = end;
                continue;
            }
            if lang == Lang::CLike && starts(i, "/*") {
                let end = text[i + 2..].find("*/").map_or(b.len(), |n| i + 2 + n + 2);
                push(Tok::Comment, i, end, &mut out);
                i = end;
                continue;
            }
        }
        if lang == Lang::Hash && c == b'#' {
            let end = text[i..].find('\n').map_or(b.len(), |n| i + n);
            push(Tok::Comment, i, end, &mut out);
            i = end;
            continue;
        }
        if matches!(lang, Lang::CLike | Lang::Hash | Lang::Json)
            && (c == b'"' || c == b'\'' || (c == b'`' && lang == Lang::CLike))
        {
            let mut j = i + 1;
            while j < b.len() && b[j] != c && b[j] != b'\n' {
                if b[j] == b'\\' && j + 1 < b.len() {
                    j += 1;
                }
                j += 1;
            }
            let end = (j + 1).min(b.len());
            push(Tok::Str, i, end, &mut out);
            i = end;
            continue;
        }
        if matches!(lang, Lang::CLike | Lang::Hash | Lang::Json) && c.is_ascii_digit() {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'.' || b[j] == b'_') {
                j += 1;
            }
            push(Tok::Num, i, j, &mut out);
            i = j;
            continue;
        }
        if matches!(lang, Lang::CLike | Lang::Hash | Lang::Json)
            && (c.is_ascii_alphabetic() || c == b'_')
        {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            let word = &text[i..j];
            let is_kw = if lang == Lang::Json {
                matches!(word, "true" | "false" | "null")
            } else {
                KEYWORDS.contains(&word)
            };
            push(
                if is_kw { Tok::Keyword } else { Tok::Plain },
                i,
                j,
                &mut out,
            );
            i = j;
            continue;
        }
        // anything else: one character of plain text
        let len = text[i..].chars().next().map_or(1, char::len_utf8);
        push(Tok::Plain, i, i + len, &mut out);
        i += len;
    }
    out
}

/// Colored monospace text for the preview window (at most the first 200,000 characters).
pub fn highlight(text: &str, ext: &str, dark: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(12.5);
    let lang = lang_for(ext);
    let mut add = |s: &str, t: Tok| {
        job.append(
            s,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: color(t, dark),
                ..Default::default()
            },
        );
    };
    if lang == Lang::Plain {
        add(text, Tok::Plain);
    } else {
        for (t, s, e) in tokenize(text, lang) {
            add(&text[s..e], t);
        }
    }
    job
}

/// Classic hex dump: offset, 16 bytes in hex, then the printable characters.
pub fn hex_dump(bytes: &[u8], max_bytes: usize) -> String {
    let shown = &bytes[..bytes.len().min(max_bytes)];
    let mut s = String::with_capacity(shown.len() * 4);
    for (n, chunk) in shown.chunks(16).enumerate() {
        s.push_str(&format!("{:08x}  ", n * 16));
        for i in 0..16 {
            match chunk.get(i) {
                Some(b) => s.push_str(&format!("{b:02x} ")),
                None => s.push_str("   "),
            }
            if i == 7 {
                s.push(' ');
            }
        }
        s.push_str(" |");
        s.extend(chunk.iter().map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '.'
            }
        }));
        s.push_str("|\n");
    }
    if bytes.len() > shown.len() {
        s.push_str(&format!(
            "… {} more bytes not shown\n",
            bytes.len() - shown.len()
        ));
    }
    s
}

/// Page `index` (counting from 0) of a PDF as an RGBA picture, and how many pages there are.
pub fn pdf_page(bytes: Vec<u8>, index: usize) -> Result<(usize, usize, Vec<u8>, usize), String> {
    use hayro::hayro_interpret::InterpreterSettings;
    use hayro::hayro_syntax::Pdf;
    use hayro::vello_cpu::color::palette::css::WHITE;
    use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
    let pdf = Pdf::new(bytes).map_err(|e| format!("This PDF could not be read: {e:?}"))?;
    let pages = pdf.pages();
    let count = pages.len();
    let page = pages
        .get(index.min(count.saturating_sub(1)))
        .ok_or("This PDF has no pages")?;
    let (w, _h) = page.render_dimensions();
    let scale = (1000.0 / w.max(1.0)).clamp(0.5, 2.5);
    let pix = render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let png = pix
        .into_png()
        .map_err(|e| format!("Could not draw the page: {e:?}"))?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    Ok((
        img.width() as usize,
        img.height() as usize,
        img.into_raw(),
        count,
    ))
}

/// A PNG, JPEG, GIF (first frame) or BMP picture as RGBA (width, height, pixels).
/// Pictures with more than 100 million pixels are refused, so a tiny file can't ask for gigabytes.
pub fn decode_image(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let bad = |e: &dyn std::fmt::Display| format!("This image could not be decoded: {e}");
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| bad(&e))?;
    let (w, h) = reader.into_dimensions().map_err(|e| bad(&e))?;
    if u64::from(w) * u64::from(h) > 100_000_000 {
        return Err(format!(
            "This picture is {w} × {h} pixels — too large to preview"
        ));
    }
    let img = image::load_from_memory(bytes)
        .map_err(|e| bad(&e))?
        .to_rgba8();
    Ok((img.width() as usize, img.height() as usize, img.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, ext: &str) -> Vec<(char, String)> {
        tokenize(text, lang_for(ext))
            .into_iter()
            .filter(|(t, _, _)| *t != Tok::Plain)
            .map(|(t, s, e)| {
                (
                    match t {
                        Tok::Comment => 'c',
                        Tok::Str => 's',
                        Tok::Num => 'n',
                        Tok::Keyword => 'k',
                        Tok::Tag => 't',
                        Tok::Plain => 'p',
                    },
                    text[s..e].to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn code_is_split_into_keywords_strings_numbers_and_comments() {
        let k = kinds(
            "fn main() { let x = 42; // go\n println!(\"hi \\\" there\"); }",
            "rs",
        );
        assert!(k.contains(&('k', "fn".into())) && k.contains(&('k', "let".into())));
        assert!(k.contains(&('n', "42".into())));
        assert!(k.contains(&('c', "// go".into())));
        assert!(k.contains(&('s', "\"hi \\\" there\"".into())), "{k:?}");
        let py = kinds("def f():\n    return 'a'  # note", "py");
        assert!(
            py.contains(&('k', "def".into()))
                && py.contains(&('c', "# note".into()))
                && py.contains(&('s', "'a'".into()))
        );
        let json = kinds("{\"a\": [1, true, null]}", "json");
        assert!(
            json.contains(&('s', "\"a\"".into()))
                && json.contains(&('k', "true".into()))
                && json.contains(&('n', "1".into()))
        );
        let html = kinds("<!-- x --><a href=\"u\">t</a>", "html");
        assert!(
            html.contains(&('c', "<!-- x -->".into()))
                && html.contains(&('s', "\"u\"".into()))
                && html.iter().any(|(k, _)| *k == 't')
        );
    }

    #[test]
    fn highlighting_never_loses_or_reorders_text() {
        for (text, ext) in [
            ("let s = \"unterminated\nnext", "rs"),
            ("/* open", "c"),
            ("<a href='x", "html"),
            ("ünïcödé = 'é'", "py"),
            ("", "rs"),
            ("# T\n> q\ntext", "md"),
        ] {
            let job = highlight(text, ext, false);
            assert_eq!(job.text, text, "{ext}");
        }
        assert_eq!(lang_for("txt"), Lang::Plain);
    }

    #[test]
    fn hex_dump_shows_offsets_bytes_and_text() {
        let d = hex_dump(b"Hello, world!\x00\x01\xff and more text here", 16);
        let first = d.lines().next().unwrap();
        assert!(
            first.starts_with("00000000  48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 00 01 ff"),
            "{first}"
        );
        assert!(first.ends_with("|Hello, world!...|"), "{first}");
        assert!(d.contains("more bytes not shown"));
        assert_eq!(hex_dump(b"", 16), "");
    }

    fn tiny_pdf() -> Vec<u8> {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << >> >>".to_string(),
        ];
        let content = "0 0 1 rg 20 20 100 50 re f";
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![];
        for (i, o) in objs.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        offsets.push(pdf.len());
        pdf.extend(
            format!(
                "4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
                content.len()
            )
            .bytes(),
        );
        let xref = pdf.len();
        pdf.extend(b"xref\n0 5\n0000000000 65535 f \n");
        for o in offsets {
            pdf.extend(format!("{o:010} 00000 n \n").bytes());
        }
        pdf.extend(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes(),
        );
        pdf
    }

    fn three_page_pdf() -> Vec<u8> {
        let sizes = [(200, 100), (100, 300), (400, 400)];
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R 5 0 R 7 0 R] /Count 3 >>".into(),
        ];
        let mut pdf_objs: Vec<(String, Option<String>)> = vec![];
        for (i, (w, h)) in sizes.iter().enumerate() {
            let content_id = 4 + i * 2;
            pdf_objs.push((format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {content_id} 0 R /Resources << >> >>"), None));
            pdf_objs.push((
                String::new(),
                Some(format!("0 0 1 rg 10 10 {} {} re f", w / 2, h / 2)),
            ));
        }
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![];
        for (i, o) in objs.drain(..).enumerate() {
            offsets.push(pdf.len());
            pdf.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        for (i, (dict, stream)) in pdf_objs.iter().enumerate() {
            offsets.push(pdf.len());
            match stream {
                None => pdf.extend(format!("{} 0 obj\n{dict}\nendobj\n", i + 3).bytes()),
                Some(s) => pdf.extend(
                    format!(
                        "{} 0 obj\n<< /Length {} >>\nstream\n{s}\nendstream\nendobj\n",
                        i + 3,
                        s.len()
                    )
                    .bytes(),
                ),
            }
        }
        let xref = pdf.len();
        pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).bytes());
        for o in &offsets {
            pdf.extend(format!("{o:010} 00000 n \n").bytes());
        }
        pdf.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                offsets.len() + 1
            )
            .bytes(),
        );
        pdf
    }

    #[test]
    fn every_page_of_a_pdf_can_be_drawn() {
        let pdf = three_page_pdf();
        let shapes: Vec<(usize, usize)> = (0..3)
            .map(|i| {
                let (w, h, _, count) = pdf_page(pdf.clone(), i).unwrap();
                assert_eq!(count, 3);
                (w, h)
            })
            .collect();
        // The pages have different proportions: 2:1, 1:3 and 1:1.
        let ratio = |s: (usize, usize)| s.0 as f32 / s.1 as f32;
        assert!(
            (ratio(shapes[0]) - 2.0).abs() < 0.1
                && (ratio(shapes[1]) - 1.0 / 3.0).abs() < 0.05
                && (ratio(shapes[2]) - 1.0).abs() < 0.05,
            "{shapes:?}"
        );
        // A page number past the end shows the last page instead of failing.
        assert_eq!(pdf_page(pdf, 99).unwrap().0, shapes[2].0);
    }

    #[test]
    fn jpeg_gif_bmp_and_png_pictures_are_decoded() {
        let img = image::RgbaImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        for fmt in [
            image::ImageFormat::Png,
            image::ImageFormat::Jpeg,
            image::ImageFormat::Gif,
            image::ImageFormat::Bmp,
        ] {
            let mut bytes = vec![];
            let rgb = image::DynamicImage::ImageRgba8(img.clone());
            let rgb = if fmt == image::ImageFormat::Jpeg {
                image::DynamicImage::ImageRgb8(rgb.to_rgb8())
            } else {
                rgb
            };
            rgb.write_to(&mut std::io::Cursor::new(&mut bytes), fmt)
                .unwrap();
            let (w, h, px) = decode_image(&bytes).unwrap_or_else(|e| panic!("{fmt:?}: {e}"));
            assert_eq!((w, h, px.len()), (40, 20, 40 * 20 * 4), "{fmt:?}");
            let left = &px[(5 * 4)..(5 * 4 + 4)];
            let right = &px[(35 * 4)..(35 * 4 + 4)];
            assert!(
                left[0] > 200 && left[2] < 60,
                "{fmt:?} left pixel is red: {left:?}"
            );
            assert!(
                right[2] > 200 && right[0] < 60,
                "{fmt:?} right pixel is blue: {right:?}"
            );
        }
        assert!(decode_image(b"definitely not a picture").is_err());
        // A header that claims a gigantic picture is refused before anything is allocated.
        let mut huge = vec![];
        image::DynamicImage::ImageRgb8(image::RgbImage::new(1, 1))
            .write_to(
                &mut std::io::Cursor::new(&mut huge),
                image::ImageFormat::Bmp,
            )
            .unwrap();
        huge[18..22].copy_from_slice(&20000u32.to_le_bytes());
        huge[22..26].copy_from_slice(&20000u32.to_le_bytes());
        assert!(decode_image(&huge).unwrap_err().contains("too large"));
    }

    #[test]
    fn first_page_of_a_pdf_is_drawn() {
        let (w, h, px) = pdf_page(tiny_pdf(), 0)
            .map(|(w, h, px, _)| (w, h, px))
            .unwrap();
        assert!(
            w > 100 && h > 40 && (w as f32 / h as f32 - 2.0).abs() < 0.1,
            "{w}x{h}"
        );
        assert_eq!(px.len(), w * h * 4);
        let blue = px
            .chunks(4)
            .filter(|p| p[2] > 200 && p[0] < 60 && p[1] < 60)
            .count();
        assert!(
            blue > w * h / 10,
            "the blue rectangle is visible ({blue} pixels)"
        );
        assert!(pdf_page(b"not a pdf".to_vec(), 0).is_err());
    }
}
