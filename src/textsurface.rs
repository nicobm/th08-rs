//! SpriteEngine::RenderText 0x4663B0 rasteriser (10 §6): 2× work surface, 4-offset black outline, colour at the centre, exact D3DX TRIANGLE 2:1 into A4R4G4B4.
//! Renderer side: `Gfx` runs it for `ResCmd::Text`; core never rasterises or reads fonts.
//! `ab_glyph` rasterises a free/open-source Linux CJK font (Noto Sans CJK, Droid Sans Fallback/Japanese,
//! WenQuanYi Micro Hei, IPA Gothic, VL Gothic, Takao, or M PLUS). The original's GDI "ＭＳ ゴシック" pixels are a
//! documented SPEC-GAP; no proprietary Microsoft font is required.

// Port font metric, no spec section: baseline of the glyph cell as a fraction of the cell height (MS Gothic ascent ≈ 0.86 em).
const BASELINE: f32 = 0.86;

// `Default`: no font (blank text); `Raster::new` does the font search.
#[derive(Default)]
pub struct Raster {
    font: Option<Face>,
}

// Port-only search order for free/open-source Linux CJK fonts; TH08_FONT overrides it.
pub const FONT_PATHS: &[&str] = &[
    // Noto Sans CJK JP (SIL OFL 1.1): preferred proportional sans face.
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Medium.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Medium.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    // Droid Sans Fallback / Japanese (Apache-2.0).
    "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/google-droid-sans-fonts/DroidSansJapanese.ttf",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/truetype/droid/DroidSansJapanese.ttf",
    "/usr/share/fonts/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/droid/DroidSansJapanese.ttf",
    // WenQuanYi Micro Hei (free Linux CJK font).
    "/usr/share/fonts/wqy-microhei-fonts/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
    // IPA Gothic, VL Gothic, Takao and M PLUS (free Linux Japanese fonts).
    "/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf",
    "/usr/share/fonts/truetype/ipafont-gothic/ipag.ttf",
    "/usr/share/fonts/ipa-gothic/ipag.ttf",
    "/usr/share/fonts/vlgothic/VL-Gothic-Regular.ttf",
    "/usr/share/fonts/truetype/vlgothic/VL-Gothic-Regular.ttf",
    "/usr/share/fonts/takao-gothic/TakaoPGothic.ttf",
    "/usr/share/fonts/takao-fonts/TakaoPGothic.ttf",
    "/usr/share/fonts/mplus/mplus-1p-regular.ttf",
    "/usr/share/fonts/truetype/mplus/mplus-1p-regular.ttf",
    "/usr/share/fonts/mplus-outline-fonts/mplus-1p-regular.ttf",
    // Serif is a last-resort fallback when no sans CJK face is installed.
    "/usr/share/fonts/google-noto-serif-cjk-vf-fonts/NotoSerifCJK-VF.ttc",
    "/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSerifCJK-Regular.ttc",
];

// Markers allowed in `FONT_PATHS`; tests enforce that only free Linux font families are searched.
#[cfg(test)]
const FREE_LINUX_FONT_MARKERS: &[&str] = &[
    "notosanscjk",
    "notoserifcjk",
    "droidsansfallback",
    "droidsansjapanese",
    "wqy-microhei",
    "ipag",
    "vlgothic",
    "takaopgothic",
    "mplus-",
];

// A parsed face; system fonts borrow the process-wide bytes.
pub type Face = ab_glyph::FontArc;

// Each system font file is read once per process and kept for its lifetime: game text shares the bytes.
static READ: std::sync::Mutex<Vec<(String, &'static [u8])>> = std::sync::Mutex::new(Vec::new());

fn read_once(path: &str) -> Option<&'static [u8]> {
    let mut read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, b)) = read.iter().find(|(p, _)| p == path) {
        return Some(b);
    }
    let bytes: &'static [u8] = Vec::leak(std::fs::read(path).ok()?);
    log::info!("CJK font: {path} ({} KiB)", bytes.len() / 1024);
    read.push((path.to_owned(), bytes));
    Some(bytes)
}

// The first of `font` (TH08_FONT) and FONT_PATHS that reads and parses; the file stays in memory once read.
pub fn system_font(font: Option<&str>) -> Option<&'static [u8]> {
    font.filter(|p| !p.is_empty())
        .into_iter()
        .chain(FONT_PATHS.iter().copied())
        .find_map(|p| {
            read_once(p).filter(|b| ab_glyph::FontRef::try_from_slice_and_index(b, 0).is_ok())
        })
}

impl Raster {
    // `font` = TH08_FONT (`CoreConfig::font`, via `Renderer::set_font`), tried before FONT_PATHS.
    pub fn new(font: Option<&str>) -> Self {
        let font = system_font(font)
            .and_then(|b| ab_glyph::FontRef::try_from_slice_and_index(b, 0).ok())
            .map(Face::new);
        if font.is_none() {
            log::warn!("no Japanese font found (set TH08_FONT); dialogue text stays blank");
        }
        Self { font }
    }

    fn mask(&mut self, s: &str, cell: f32, x: f32, y: f32, w: usize, h: usize) -> Vec<u8> {
        let mut out = vec![0u8; w * h];
        let fonts: Vec<&Face> = self.font.iter().collect();
        glyph_mask(&fonts, &Run::plain(s, cell, x, y), &mut out, w, h);
        out
    }
}

// One line of text in 2× work-surface pixels: glyph cell height, horizontal scale, pen start, cell top.
struct Run<'a> {
    s: &'a str,
    cell: f32,
    sx: f32,
    x: f32,
    y: f32,
}

impl<'a> Run<'a> {
    fn plain(s: &'a str, cell: f32, x: f32, y: f32) -> Self {
        Self {
            s,
            cell,
            sx: 1.0,
            x,
            y,
        }
    }
}

// The first font of the stack that has a glyph for `ch` (else the first font's .notdef).
fn pick<'f>(fonts: &[&'f Face], ch: char) -> Option<&'f Face> {
    use ab_glyph::Font;
    fonts
        .iter()
        .find(|f| f.glyph_id(ch).0 != 0)
        .or(fonts.first())
        .copied()
}

// Glyph scale of `font` for a cell `cell` px high (the em box fills the cell like GDI's character height).
fn font_scale(font: &Face, cell: f32, sx: f32) -> ab_glyph::PxScale {
    use ab_glyph::Font;
    let em = font.units_per_em().unwrap_or(1000.0);
    let v = cell * font.height_unscaled() / em;
    ab_glyph::PxScale { x: v * sx, y: v }
}

// Coverage of run `r` max-blended into the w×h buffer `out`.
fn glyph_mask(fonts: &[&Face], r: &Run, out: &mut [u8], w: usize, h: usize) {
    use ab_glyph::{Font, ScaleFont, point};
    let mut pen = r.x;
    for ch in r.s.chars() {
        let Some(font) = pick(fonts, ch) else { return };
        let scale = font_scale(font, r.cell, r.sx);
        let id = font.glyph_id(ch);
        let g = id.with_scale_and_position(scale, point(pen, r.y + r.cell * BASELINE));
        pen += font.as_scaled(scale).h_advance(id);
        let Some(o) = font.outline_glyph(g) else {
            continue;
        };
        let b = o.px_bounds();
        o.draw(|gx, gy, c| {
            let (px, py) = (
                b.min.x as i32 + gx.cast_signed(),
                b.min.y as i32 + gy.cast_signed(),
            );
            if let (Ok(px), Ok(py)) = (usize::try_from(px), usize::try_from(py))
                && px < w
                && py < h
            {
                let v = &mut out[py * w + px];
                *v = (*v).max(coverage_u8(c));
            }
        });
    }
}

// Glyph coverage 0 … 1 as a byte (port raster, truncating like the original's ftol).
#[expect(clippy::cast_sign_loss, reason = "clamped to 0 … 255 first")]
fn coverage_u8(c: f32) -> u8 {
    (c.clamp(0.0, 1.0) * 255.0) as u8
}

impl Raster {
    // One text row, RGBA w×size (10 §6): GDI height 2·size − 2 at 2×, outline ±2 px (10 §6), then 2:1 downsample.
    // `outline` = −1 → ±1 px offsets (2× space), else ±2 px; `x` is the text start in strip pixels.
    pub fn render_outline(
        &mut self,
        s: &str,
        color: [u8; 3],
        w: usize,
        size: usize,
        x: f32,
        outline: i32,
    ) -> Vec<u8> {
        let (w2, h2) = work_size(w, size);
        let mask = self.mask(s, (2 * size - 2) as f32, 2.0 * x, 0.0, w2, h2);
        finish(&mask, color, w, size, outline)
    }
}

// The 2× work rect: a fresh 1024-wide A1R5G5B5 DIB per call, copied as (0, 0, min(2w, 1024), 2·size) (10 §6).
fn work_size(w: usize, size: usize) -> (usize, usize) {
    ((2 * w).min(DIB_W), 2 * size + 6)
}

// 10 §6 steps 2–5 over a coverage mask of the work rect: outline, colour, gradient, TRIANGLE 2:1, RGBA w×size.
fn finish(mask: &[u8], color: [u8; 3], w: usize, size: usize, outline: i32) -> Vec<u8> {
    let o = if outline == -1 { 1 } else { 2 };
    let c0 = 2;
    let (w2, h2) = work_size(w, size);
    let mut dib = vec![Px::default(); w2 * h2];
    // Outline always black at (2x+2±o, 2), (2x+2, 2±o), then the colour at the centre (2x+2, 2) (10 §6).
    let edge = [0; 3];
    for (dx, dy, c) in [
        (c0 + o, c0, edge),
        (c0 - o, c0, edge),
        (c0, c0 - o, edge),
        (c0, c0 + o, edge),
        (c0, c0, color),
    ] {
        for y in 0..h2 - dy {
            for x in 0..w2 - dx {
                let a = mask[y * w2 + x];
                if a != 0 {
                    dib[(y + dy) * w2 + x + dx].text_out(c, a);
                }
            }
        }
    }
    gradient(&mut dib, w2, h2, outline == -1);
    let out = triangle_2to1(&dib, w2, 2 * size);
    let mut rgba = vec![0u8; w * size * 4];
    for y in 0..size {
        for x in 0..w2 / 2 {
            let p = out[y * (w2 / 2) + x];
            let d = &mut rgba[(y * w + x) * 4..][..4];
            // A4R4G4B4 texel as sampled: 4-bit channels widened by ×17.
            for (k, v) in [p >> 8 & 15, p >> 4 & 15, p & 15, p >> 12]
                .into_iter()
                .enumerate()
            {
                d[k] = (v * 17) as u8;
            }
        }
    }
    rgba
}

// Rasteriser DIB row width in pixels (10 §6 step 1).
const DIB_W: usize = 1024;

// One A1R5G5B5 DIB pixel: 5-bit R, G, B and the alpha bit (10 §6 steps 1–4).
#[derive(Clone, Copy, Default)]
struct Px {
    rgb: [u32; 3],
    alpha: bool,
}

impl Px {
    // A GDI antialiased TextOut sample: blend over the pixel, 15-bit result. The two alpha-bit inversions (steps 2, 4)
    // leave exactly the GDI-touched pixels opaque (1-bit alpha). Coverage and blend are platform, like the glyphs.
    fn text_out(&mut self, c: [u8; 3], a: u8) {
        let a = u32::from(a);
        for (d, c) in self.rgb.iter_mut().zip(c) {
            let d8 = *d << 3 | *d >> 2;
            *d = ((u32::from(c) * a + d8 * (255 - a)) / 255) >> 3;
        }
        self.alpha = true;
    }
}

// Post-pass 0x43F31C (10 §6 step 4): alpha 0 → colour 0; alpha 1 → vertical gradient in 5-bit integer arithmetic.
// c / N are byte offsets in the 1024-pixel-row DIB over the region rows 0 … h−1 (exact for the 512-wide text
// textures; a narrower strip gets the left part of that region).
fn gradient(dib: &mut [Px], w: usize, h: usize, flag: bool) {
    let row = DIB_W;
    let n = (2 * row * h) as u32;
    for y in 0..h {
        for x in 0..w {
            let p = &mut dib[y * w + x];
            if !p.alpha {
                p.rgb = [0; 3];
                continue;
            }
            let c = (2 * (y * row + x)) as u32;
            let [r, g, b] = &mut p.rgb;
            if *b > *r {
                let d = if flag { 4 } else { 2 };
                *b -= *b * c / n / d;
                *g -= *g * c / n / d;
            } else if flag {
                *r -= *r * c / n / 4;
                *g -= *g * c / n / 4;
            } else {
                *r -= *r * c * 2 / n / 3;
                *g -= *g * c * 2 / n / 3;
            }
            p.rgb = p.rgb.map(|v| v.min(31));
        }
    }
}

// D3DX filter TRIANGLE at exactly 2:1 (10 §6 "TRIANGLE 2:1"): source rows 0 … sh−1 of the w-wide DIB into A4R4G4B4
// (returned as u16 0xARGB). Unweighted channels, taps 2j−1 … 2j+2 with weights 1/16, 7/16, 7/16, 1/16 wrapping in the
// source rect, f32 sums in source (row, column) order, trunc(acc·15 + 0.5).
#[expect(clippy::cast_sign_loss, reason = "trunc of a non-negative sum (10 §6)")]
fn triangle_2to1(src: &[Px], w: usize, sh: usize) -> Vec<u16> {
    const W: [f32; 4] = [1.0 / 16.0, 7.0 / 16.0, 7.0 / 16.0, 1.0 / 16.0];
    let taps = |j: usize, n: usize| {
        let mut t: [(usize, f32); 4] = std::array::from_fn(|k| ((2 * j + n + k - 1) % n, W[k]));
        t.sort_by_key(|&(i, _)| i);
        t
    };
    let k31 = 1.0f32 / 31.0;
    let (dw, dh) = (w / 2, sh / 2);
    let mut out = vec![0u16; dw * dh];
    for j in 0..dh {
        let ty = taps(j, sh);
        for i in 0..dw {
            let tx = taps(i, w);
            let mut acc = [0f32; 4];
            for &(sy, wy) in &ty {
                for &(sx, wx) in &tx {
                    let p = src[sy * w + sx];
                    let wt = wy * wx;
                    for (a, &c) in acc.iter_mut().zip(&p.rgb) {
                        *a += wt * (c as f32 * k31);
                    }
                    acc[3] += wt * if p.alpha { 1.0 } else { 0.0 };
                }
            }
            let q = acc.map(|a| (a * 15.0 + 0.5) as u16);
            out[j * dw + i] = q[3] << 12 | q[0] << 8 | q[1] << 4 | q[2];
        }
    }
    out
}

// Display-text payloads and printf formatting: the Shift-JIS bytes the original renders.



use crate::out::builtin::Builtin;

// printf argument of a `Builtin` format: an integer, or a text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FmtArg {
    Int(i64),
    Text(Text),
}

// A displayed string: Shift-JIS bytes as stored in the original data or built by the port.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Text {
    pub raw: SjisString,
}

impl Text {
    pub fn new(raw: SjisString) -> Self {
        Self { raw }
    }

    // Port-built text (digits, padding, literals).
    pub fn new_str(s: &str) -> Self {
        Self::new(encode(s))
    }
}

impl Builtin {
    // The literal as a text.
    pub fn txt(self) -> Text {
        Text::new_str(self.text())
    }

    // The printf format filled with `args` (`sprintf`).
    pub fn fmt(self, args: &[FmtArg]) -> Text {
        Text::new(SjisString(sprintf(encode(self.text()).as_bytes(), args)))
    }
}

// C printf subset of the exe formats (`%s`, `%d` with flags `-`/`0`, width, `.precision`; `%%`) over bytes, so it
// runs on Shift-JIS and UTF-8 alike ('%' is never a cp932 trail byte). A missing or mismatched argument prints nothing.
pub fn sprintf(fmt: &[u8], args: &[FmtArg]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut next = args.iter();
    let mut i = 0;
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != b'%' {
            out.push(c);
            continue;
        }
        let (mut left, mut zero) = (false, false);
        while let Some(&f) = fmt.get(i).filter(|f| matches!(f, b'-' | b'0')) {
            left |= f == b'-';
            zero |= f == b'0';
            i += 1;
        }
        let width = number(fmt, &mut i);
        let prec = if fmt.get(i) == Some(&b'.') {
            i += 1;
            Some(number(fmt, &mut i))
        } else {
            None
        };
        let conv = fmt.get(i).copied().unwrap_or(0);
        i += 1;
        let body = match (conv, next.next()) {
            (b'%', _) => b"%".to_vec(),
            (b'd', Some(FmtArg::Int(v))) => {
                let digits = v.unsigned_abs().to_string();
                let digits = format!("{digits:0>p$}", p = prec.unwrap_or(1));
                let sign = if *v < 0 { "-" } else { "" };
                let s = if zero && !left && prec.is_none() {
                    format!("{sign}{digits:0>w$}", w = width.saturating_sub(sign.len()))
                } else {
                    format!("{sign}{digits}")
                };
                s.into_bytes()
            }
            (b's', Some(FmtArg::Text(t))) => t.raw.as_bytes().to_vec(),
            _ => Vec::new(),
        };
        // Width counts bytes, as the original's cp932 `sprintf` does.
        let pad = width.saturating_sub(body.len());
        if !left {
            out.extend(std::iter::repeat_n(b' ', pad));
        }
        out.extend_from_slice(&body);
        if left {
            out.extend(std::iter::repeat_n(b' ', pad));
        }
    }
    out
}

// Decimal digits at `*i` (printf width / precision), advancing `*i`.
fn number(fmt: &[u8], i: &mut usize) -> usize {
    let mut n = 0usize;
    while let Some(d) = fmt.get(*i).filter(|d| d.is_ascii_digit()) {
        n = n * 10 + usize::from(d - b'0');
        *i += 1;
    }
    n
}

// Shift-JIS (cp932) game text kept as bytes (msg 10 §2, musiccmt 16 §5.1, .end 16 §1.3, spell names 15 §2.5).

use std::fmt;
use std::ops::Deref;

// Borrowed Shift-JIS bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SjisStr<'a>(pub &'a [u8]);

// Owned Shift-JIS bytes.
#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct SjisString(pub Vec<u8>);

pub fn decode(bytes: &[u8]) -> String {
    encoding_rs::SHIFT_JIS.decode(bytes).0.into_owned()
}

impl<'a> SjisStr<'a> {
    pub fn as_bytes(&self) -> &'a [u8] {
        self.0
    }
    pub fn decode(&self) -> String {
        decode(self.0)
    }
    pub fn to_owned(&self) -> SjisString {
        SjisString(self.0.to_vec())
    }
}

// Port-built text (literals, numbers) to Shift-JIS; every such string is cp932-representable (checked in debug).
pub fn encode(s: &str) -> SjisString {
    let (b, _, bad) = encoding_rs::SHIFT_JIS.encode(s);
    debug_assert!(!bad, "not Shift-JIS representable: {s:?}");
    SjisString(b.into_owned())
}

impl SjisString {
    // Appends port-built text (`encode`).
    pub fn push_str(&mut self, s: &str) {
        self.0.extend_from_slice(&encode(s).0);
    }
    pub fn push_bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    pub fn as_sjis(&self) -> SjisStr<'_> {
        SjisStr(&self.0)
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
    pub fn decode(&self) -> String {
        decode(&self.0)
    }
}

impl Deref for SjisStr<'_> {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.0
    }
}

impl Deref for SjisString {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for SjisString {
    fn from(b: Vec<u8>) -> Self {
        Self(b)
    }
}

impl From<&[u8]> for SjisString {
    fn from(b: &[u8]) -> Self {
        Self(b.to_vec())
    }
}

impl fmt::Debug for SjisStr<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.decode(), f)
    }
}

impl fmt::Debug for SjisString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.decode(), f)
    }
}

impl fmt::Display for SjisStr<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.decode())
    }
}

impl fmt::Display for SjisString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.decode())
    }
}

#[cfg(test)]
mod sjis_tests {
    use super::*;

    #[test]
    fn decode_round() {
        let s = SjisString(vec![0x83, 0x76, 0x83, 0x8C, b'A']);
        assert_eq!(s.decode(), "プレA");
        assert_eq!(s.as_sjis().len(), 5);
        assert_eq!(format!("{s}"), "プレA");
        assert_eq!(encode("プレA"), s);
        let mut t = encode("Ｎｏ．");
        t.push_bytes(&[0x83, 0x76]);
        t.push_str("　");
        assert_eq!(t.decode(), "Ｎｏ．プ　");
    }
}
#[cfg(test)]
mod text_payload_tests {
    use super::*;

    fn p(fmt: &str, args: &[FmtArg]) -> String {
        String::from_utf8(sprintf(fmt.as_bytes(), args)).unwrap()
    }

    #[test]
    fn printf_subset() {
        use FmtArg::Int;
        assert_eq!(p("%3d/%3d", &[Int(7), Int(123)]), "  7/123");
        assert_eq!(p("%.2d:%.2d", &[Int(5), Int(-1)]), "05:-01");
        assert_eq!(
            p("%6d|%-4d|%05d|%%", &[Int(-42), Int(3), Int(-7)]),
            "   -42|3   |-0007|%"
        );
        let t = FmtArg::Text(Text::new(SjisString(b"ab".to_vec())));
        assert_eq!(p("[%s] %4s", &[t.clone(), t]), "[ab]   ab");
    }

    #[test]
    fn builtin_text_is_sjis() {
        for b in [
            Builtin::MenuTop(0),
            Builtin::SpHint { card: 210, line: 1 },
            Builtin::StatsRow,
        ] {
            assert_eq!(encode(b.text()).decode(), b.text(), "{b:?}");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn white() -> Px {
        Px {
            rgb: [31; 3],
            alpha: true,
        }
    }

    // 10 §6: one white opaque source pixel → 0x3333 in its destination pixel, nothing elsewhere.
    #[test]
    fn triangle_impulse() {
        let (w, h) = (16, 8);
        let mut src = vec![Px::default(); w * h];
        src[2 * w + 3] = white();
        let out = triangle_2to1(&src, w, h);
        for (k, &v) in out.iter().enumerate() {
            assert_eq!(v, if k == w / 2 + 1 { 0x3333 } else { 0 }, "{k}");
        }
    }

    // Unweighted channels: an alpha-0 white pixel still adds colour; taps wrap at the rect edges.
    #[test]
    fn triangle_unweighted_wrap() {
        let (w, h) = (8, 4);
        let src = vec![
            Px {
                rgb: [31; 3],
                alpha: false
            };
            w * h
        ];
        assert!(triangle_2to1(&src, w, h).iter().all(|&v| v == 0x0FFF));
        // Source column 0 feeds destination column dw−1 with 1/16 (wrap) and column 0 with 7/16.
        let mut src = vec![Px::default(); w * h];
        for y in 0..h {
            src[y * w] = Px {
                rgb: [0; 3],
                alpha: true,
            };
        }
        let out = triangle_2to1(&src, w, h);
        for row in out.chunks_exact(w / 2) {
            assert_eq!(row, [0x7000, 0, 0, 0x1000]);
        }
    }

    // 10 §6 step 4: gradient on opaque pixels only; B > R loses up to ½ of B and G at the region bottom.
    #[test]
    fn gradient_rows() {
        let (w, h) = (1024, 36);
        let mut dib = vec![Px::default(); w * h];
        dib[0] = white();
        dib[(h - 1) * w] = Px {
            rgb: [0, 31, 31],
            alpha: true,
        };
        dib[(h - 1) * w + 1] = Px {
            rgb: [31, 31, 0],
            alpha: true,
        };
        dib[1].rgb = [5; 3];
        gradient(&mut dib, w, h, false);
        assert_eq!(dib[0].rgb, [31; 3]);
        assert_eq!(dib[1].rgb, [0; 3]);
        assert_eq!(dib[(h - 1) * w].rgb, [0, 16, 16]);
        assert_eq!(dib[(h - 1) * w + 1].rgb, [11, 11, 0]);
    }
}

#[cfg(test)]
mod font_tests {
    // The second lookup returns the same bytes, so the file was read once.
    #[test]
    fn system_font_read_once() {
        if let Some(a) = super::system_font(None) {
            assert!(std::ptr::eq(a, super::system_font(None).unwrap()));
        }
    }

    // The dialogue rasterizer must only search free/open-source Linux CJK font families.
    #[test]
    fn font_search_uses_free_linux_cjk_fonts() {
        assert!(!super::FONT_PATHS.is_empty());
        for path in super::FONT_PATHS {
            assert!(path.starts_with("/usr/share/fonts/"), "not a Linux font path: {path}");
            let lower = path.to_ascii_lowercase();
            assert!(
                super::FREE_LINUX_FONT_MARKERS.iter().any(|marker| lower.contains(marker)),
                "font is not an allowed free Linux CJK family: {path}"
            );
        }
    }
}
