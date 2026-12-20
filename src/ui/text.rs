//! Measuring and shaping UI text for the scene UI and the gameplay-overlay fallback.
use crate::ui::scene::Face;
use crate::ui::wrap::{latin_dots, pieces};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Mutex;
use swash::FontRef;
use swash::shape::ShapeContext;
use swash::text::{Codepoint, Script};

// Bundled UI fonts were removed with i18n/ in 0fd3ff8; both slices are empty in this tree.
pub const SERIF_FONT: &[u8] = &[];
pub const SANS_FONT: &[u8] = &[];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub height: f32,
}

// Text sizes in points for a layout; the renderer's shaper and test doubles implement it.
pub trait Measure {
    fn width(&self, text: &str, face: Face, size: f32) -> f32;
    fn line(&self, face: Face, size: f32) -> LineMetrics;
}

// The lines of `text` in at most `max` points: breaks at newlines and between `wrap::pieces`; a piece wider than
// `max` stays whole on its own line.
pub fn wrap_lines(text: &str, max: f32, face: Face, size: f32, m: &dyn Measure) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for piece in pieces(para) {
            let next = format!("{line}{piece}");
            if line.is_empty() || m.width(next.trim_end(), face, size) <= max {
                line = next;
            } else {
                out.push(line.trim_end().to_string());
                line = piece.to_string();
            }
        }
        out.push(line.trim_end().to_string());
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub id: u16,
    pub fallback: bool,
    // Pen position in ems from the start of the run.
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, PartialEq)]
pub struct Shaped {
    pub glyphs: Vec<Glyph>,
    // Ems.
    pub width: f32,
}

const SHAPE_CACHE: usize = 4096;

static CONFIGURED_FONT: Mutex<Option<String>> = Mutex::new(None);
static SYSTEM_CACHE: Mutex<Option<(Option<String>, Option<&'static [u8]>)>> = Mutex::new(None);

pub(crate) fn set_font(font: Option<&str>) {
    let normalized = font.filter(|p| !p.is_empty()).map(str::to_owned);
    let mut cfg = CONFIGURED_FONT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *cfg != normalized {
        *cfg = normalized;
        let mut cache = SYSTEM_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *cache = None;
    }
}

fn configured_font_key() -> Option<String> {
    let cfg = CONFIGURED_FONT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    cfg.or_else(|| std::env::var("TH08_FONT").ok().filter(|v| !v.is_empty()))
}

fn font_data(face: Face) -> Option<&'static [u8]> {
    let bundled = match face {
        Face::Serif => SERIF_FONT,
        Face::Sans | Face::OverlaySans => SANS_FONT,
    };
    if !bundled.is_empty() {
        return Some(bundled);
    }
    let key = configured_font_key();
    {
        let cache = SYSTEM_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((cached_key, data)) = &*cache
            && *cached_key == key
        {
            return *data;
        }
    }
    let data = crate::render::text::system_font(key.as_deref());
    if data.is_none() {
        log::warn!("no system UI font found (set TH08_FONT); UI text stays blank");
    }
    let mut cache = SYSTEM_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *cache = Some((key, data));
    data
}

// The bundled UI font, or the first readable system CJK font (`TH08_FONT`, then `FONT_PATHS`).
pub fn font(face: Face) -> Option<FontRef<'static>> {
    font_data(face).and_then(|data| FontRef::from_index(data, 0))
}

#[derive(Default)]
struct Cache {
    ctx: ShapeContext,
    runs: [HashMap<String, Rc<Shaped>>; 3],
}

// Shapes and measures on the CPU; the results are cached per string.
#[derive(Default)]
pub struct Shaper {
    cache: RefCell<Cache>,
    fallback: Option<FontRef<'static>>,
}

fn runs(text: &str, uses_fallback: impl Fn(char) -> bool) -> Vec<(Script, bool, &str)> {
    let mut out: Vec<(Script, bool, usize)> = Vec::new();
    for (at, c) in text.char_indices() {
        let script = c.script();
        let fallback = uses_fallback(c);
        let neutral = matches!(script, Script::Common | Script::Inherited | Script::Unknown);
        match out.last_mut() {
            Some((s, f, _)) if *f == fallback && (neutral || *s == script) => {}
            Some((s, f, _)) if *f == fallback && *s == Script::Common => *s = script,
            _ => out.push((script, fallback, at)),
        }
    }
    let ends = out.iter().skip(1).map(|r| r.2).chain([text.len()]);
    out.iter()
        .zip(ends)
        .map(|(&(script, fallback, at), end)| (script, fallback, &text[at..end]))
        .collect()
}

impl Shaper {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set_fallback(&mut self, data: Option<&'static [u8]>) {
        self.fallback = data.and_then(|data| FontRef::from_index(data, 0));
        for map in &mut self.cache.get_mut().runs {
            map.clear();
        }
    }

    pub(crate) fn fallback(&self) -> Option<FontRef<'static>> {
        self.fallback
    }

    pub fn shape(&self, text: &str, face: Face) -> Rc<Shaped> {
        let c = &mut *self.cache.borrow_mut();
        let map = &mut c.runs[face as usize];
        if let Some(s) = map.get(text) {
            return s.clone();
        }
        if map.len() >= SHAPE_CACHE {
            map.clear();
        }
        let fallback = if face == Face::OverlaySans {
            self.fallback
        } else {
            None
        };
        let shaped = Rc::new(shape_uncached(&mut c.ctx, text, face, fallback));
        map.insert(text.to_string(), shaped.clone());
        shaped
    }
}

fn covered(text: &str, primary: FontRef<'_>, fallback: Option<FontRef<'_>>) -> String {
    let map = primary.charmap();
    let other = fallback.map(|f| f.charmap());
    text.chars()
        .map(|c| {
            if c.is_control()
                || c.is_whitespace()
                || map.map(c) != 0
                || other.is_some_and(|m| m.map(c) != 0)
            {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn shape_uncached(
    ctx: &mut ShapeContext,
    text: &str,
    face: Face,
    fallback: Option<FontRef<'static>>,
) -> Shaped {
    let Some(primary) = font(face) else {
        return Shaped {
            glyphs: Vec::new(),
            width: 0.0,
        };
    };
    let text = covered(&latin_dots(text), primary, fallback);
    let map = primary.charmap();
    let other = fallback.map(|f| f.charmap());
    let mut glyphs = Vec::new();
    let mut pen = 0.0;
    for (script, uses_fallback, run) in runs(&text, |c| {
        other.is_some_and(|m| map.map(c) == 0 && m.map(c) != 0)
    }) {
        let f = if uses_fallback {
            fallback.expect("covered by fallback")
        } else {
            primary
        };
        let mut shaper = ctx.builder(f).script(script).size(1.0).build();
        shaper.add_str(run);
        shaper.shape_with(|cluster| {
            for g in cluster.glyphs {
                glyphs.push(Glyph {
                    id: g.id,
                    fallback: uses_fallback,
                    x: pen + g.x,
                    y: g.y,
                });
                pen += g.advance;
            }
        });
    }
    Shaped { glyphs, width: pen }
}

impl Measure for Shaper {
    fn width(&self, text: &str, face: Face, size: f32) -> f32 {
        self.shape(text, face).width * size
    }

    fn line(&self, face: Face, size: f32) -> LineMetrics {
        let Some(font) = font(face) else {
            return LineMetrics {
                ascent: size * 0.88,
                descent: size * 0.12,
                height: size,
            };
        };
        let m = font.metrics(&[]).scale(size);
        LineMetrics {
            ascent: m.ascent,
            descent: m.descent,
            height: m.ascent + m.descent + m.leading,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every char is 10 points wide.
    struct Fixed;
    impl Measure for Fixed {
        fn width(&self, text: &str, _: Face, _: f32) -> f32 {
            10.0 * text.chars().count() as f32
        }
        fn line(&self, _: Face, size: f32) -> LineMetrics {
            LineMetrics {
                ascent: size,
                descent: 0.0,
                height: size,
            }
        }
    }

    #[test]
    fn wrap_keeps_words_and_newlines() {
        let w = |t, max| wrap_lines(t, max, Face::Serif, 20.0, &Fixed);
        assert_eq!(w("Master volume level", 130.0), ["Master volume", "level"]);
        assert_eq!(w("a\nb c", 500.0), ["a", "b c"]);
        assert_eq!(
            w("Extraordinarily short", 50.0),
            ["Extraordinarily", "short"]
        );
    }

    #[test]
    fn wrap_japanese_only_between_phrases_with_kinsoku() {
        let t = "ゲーム本来のBGM音量はそのままです。";
        let lines = wrap_lines(t, 90.0, Face::Serif, 20.0, &Fixed);
        assert!(lines.len() > 1, "{lines:?}");
        assert_eq!(lines.concat(), t);
        let cuts = pieces(t);
        for l in &lines {
            assert!(
                cuts.iter().any(|p| l.ends_with(p.trim_end())),
                "{l} {cuts:?}"
            );
            assert!(!l.starts_with('。'), "{lines:?}");
        }
    }

    #[test]
    fn real_fonts_cover_en_ru_ja_and_measure_linearly() {
        if font(Face::Serif).is_none() {
            return;
        }
        let s = Shaper::new();
        for t in ["Master volume", "Громкость музыки", "音量の設定"] {
            let one = s.width(t, Face::Serif, 10.0);
            assert!(one > 0.0);
            assert!((s.width(t, Face::Serif, 30.0) - one * 3.0).abs() < 1e-3);
            assert!(
                s.shape(t, Face::Serif).glyphs.iter().all(|g| g.id != 0),
                "{t}"
            );
        }
    }

    #[test]
    fn characters_outside_the_font_shape_as_a_question_mark() {
        if font(Face::Serif).is_none() {
            return;
        }
        let s = Shaper::new();
        for face in [Face::Serif, Face::Sans] {
            let odd = s.shape("Pad 手柄\u{1F3AE}ẞ", face);
            assert!(odd.glyphs.iter().all(|g| g.id != 0), "{face:?}");
            assert_eq!(
                odd.width,
                s.shape(
                    &covered(
                        "Pad 手柄\u{1F3AE}ẞ",
                        font(face).expect("system font checked above"),
                        None,
                    ),
                    face,
                )
                    .width
            );
        }
    }

    #[test]
    fn ellipsis_follows_the_script() {
        if font(Face::Serif).is_none() {
            return;
        }
        let s = Shaper::new();
        assert_eq!(
            s.shape("Quit…", Face::Serif).glyphs.len(),
            s.shape("Quit...", Face::Serif).glyphs.len()
        );
    }

    #[test]
    fn set_font_propagates_to_ui_font_and_clears_when_unset() {
        let existing = crate::render::text::FONT_PATHS
            .iter()
            .copied()
            .find(|p| std::path::Path::new(p).is_file());
        let Some(path) = existing else {
            return;
        };
        set_font(Some(path));
        assert_eq!(configured_font_key().as_deref(), Some(path));
        assert!(font(Face::Serif).is_some());
        set_font(None);
    }

    #[test]
    fn the_ui_module_has_no_gpu_window_or_toolkit_dependency() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "rs"))
            .collect();
        files.sort();
        assert!(!files.is_empty());
        for file in files {
            let source = std::fs::read_to_string(&file).unwrap();
            let production = source.split("#[cfg(test)]").next().unwrap_or(&source);
            for dep in ["wgpu", "winit", "egui", "slint"] {
                assert!(!production.contains(dep), "{}: {dep}", file.display());
            }
        }
    }
}
