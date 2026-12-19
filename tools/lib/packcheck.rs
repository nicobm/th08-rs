//! pack-check: a presentation pack against its font and the translated text layout — glyphs
//! the pack font lacks, per-site overflow (`Raster::render_layout` rules), unknown and unmapped keys.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use anyhow::Result;
use crate::core::builtin::Builtin;
use crate::core::drawlist::{Align, TextSite};
use crate::core::textref::{END_FILES, MSG_FILES};
use crate::formats::scoredat::CARDS;
use crate::render::text::{MIN_FIT_SCALE, Overflow, Raster};
use crate::render::textdb::PackText;

// Strip font size of every text caller (10 §6: font byte 0 → 15; dialogue font_size = 15).
const SIZE: usize = 15;

#[derive(Default)]
pub struct Summary {
    pub text: String,
    // Unknown keys, mount warnings or glyphs no font has.
    pub errors: usize,
}

// A builtin printf format with sample arguments (`%d` → zeros of its width, `%s` → a 12-letter word), for widths.
fn sample(s: &str) -> String {
    let Ok(specs) = printf_specs(s) else {
        return s.to_string();
    };
    let mut out = s.replace("%%", "%");
    for sp in specs {
        let w: usize = sp
            .trim_start_matches('%')
            .trim_start_matches(['-', '0'])
            .split(['.', 'd', 's'])
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let r = if sp.ends_with('d') {
            "0".repeat(w.max(3))
        } else {
            "Mmmmmmmmmmmm".to_string()
        };
        out = out.replacen(&sp, &r, 1);
    }
    out
}

// printf conversions of a format (flags, width, precision, conversion), `%%` excluded.
fn printf_specs(s: &str) -> Result<Vec<String>, String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        let st = i;
        i += 1;
        while i < b.len() && (b"-0+ #".contains(&b[i]) || b[i].is_ascii_digit() || b[i] == b'.') {
            i += 1;
        }
        match b.get(i) {
            Some(b'%') if i == st + 1 => {}
            Some(b'd' | b's') => out.push(s[st..=i].to_string()),
            _ => return Err(s[st..(i + 1).min(s.len())].to_string()),
        }
        i += 1;
    }
    Ok(out)
}

// Every key form a pack may carry, checked structurally: known file / card / builtin names.
fn key_known(key: &str) -> bool {
    let parts: Vec<&str> = key.split('/').collect();
    let num = |s: &str| s.parse::<u32>().is_ok();
    match parts.as_slice() {
        ["msg", f, e, n] => {
            f.strip_suffix(".dat")
                .is_some_and(|f| MSG_FILES.contains(&f))
                && num(e)
                && num(n)
        }
        ["spell", c, field] => c
            .parse::<u16>()
            .is_ok_and(|c| usize::from(c) < CARDS)
            && matches!(*field, "name" | "owner" | "comment0" | "comment1"),
        ["end", f, l] => END_FILES.contains(f) && num(l),
        ["music", t, "title"] => num(t),
        ["musiccmt", t, l] => num(t) && num(l),
        ["builtin", b] => Builtin::all().iter().any(|x| x.key() == *b),
        _ => false,
    }
}

// Where a key is drawn: site, placement and the sprite's right edge.
fn site_of(key: &str) -> Option<(TextSite, Align, f32)> {
    let mut p = key.split('/');
    let kind = p.next()?;
    let rest = p.next_back().unwrap_or("");
    Some(match kind {
        "msg" => (TextSite::Dialogue, Align::Left, 320.0),
        "spell" if rest == "name" => (TextSite::Spell, Align::Right(320.0), 320.0),
        "spell" => (TextSite::MenuList, Align::Left, 512.0),
        "end" => (TextSite::Ending, Align::Left, 512.0),
        "music" | "musiccmt" => (TextSite::MusicRoom, Align::Left, 512.0),
        "builtin" => {
            let b = key.strip_prefix("builtin/")?;
            if b.starts_with("menu.") {
                (TextSite::MenuDesc, Align::Centre(256.0), 512.0)
            } else if b == "spell.resurrection" {
                (TextSite::Spell, Align::Right(320.0), 320.0)
            } else if b.starts_with("bomb.") {
                (TextSite::Spell, Align::Left, 320.0)
            } else if b.starts_with("music.") || b == "unknown8" {
                (TextSite::MusicRoom, Align::Left, 512.0)
            } else {
                (TextSite::MenuList, Align::Left, 512.0)
            }
        }
        _ => return None,
    })
}

// The texts of a pack as the mount reads them: every `text/*.json` object, later files overriding earlier ones.
fn texts(files: &[(String, Vec<u8>)]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (p, b) in files {
        let l = p.to_ascii_lowercase();
        if !(l.starts_with("text/") && l.ends_with(".json")) {
            continue;
        }
        if let Ok(m) = serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(b) {
            for (k, v) in m {
                if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
                    out.insert(k, s.to_string());
                }
            }
        }
    }
    out
}

// Capacity of a mode in units of the strip room: shrink / squeeze down to MIN_FIT, wrap = two such lines.
fn capacity(m: Overflow) -> f32 {
    match m {
        Overflow::Clip => 1.0,
        Overflow::Shrink | Overflow::Squeeze => 1.0 / MIN_FIT_SCALE,
        Overflow::Wrap => 2.0 / MIN_FIT_SCALE,
    }
}

// Overflow counts of one site.
#[derive(Default)]
struct Site {
    n: usize,
    over: usize,
    cut: usize,
    worst: Vec<(f32, String)>,
}

pub fn check(files: &[(String, Vec<u8>)], max: usize) -> Result<Summary> {
    let m = crate::packs::mount(files, "pack")?;
    let mut sum = Summary::default();
    let o = &mut sum.text;
    let tx = texts(files);
    writeln!(
        o,
        "pack {} ({}): {} texts, {} images, {} pack fonts",
        m.id,
        m.language,
        tx.len(),
        m.overlay.len(),
        m.text.fonts.len()
    )?;
    writeln!(o, "mount warnings: {}", m.warnings.len())?;
    for w in m.warnings.iter().take(max) {
        writeln!(o, "  {w}")?;
    }
    sum.errors += m.warnings.len();
    let mut r = Raster::new(None, m.text.fonts.clone());
    sum.errors += glyphs(o, &r, &tx, max)?;
    sum.errors += overflow(o, &mut r, &m.text, &tx, max)?;
    Ok(sum)
}

// Characters the pack font lacks (drawn from the system font) and those no font has; returns the latter count.
fn glyphs(o: &mut String, r: &Raster, tx: &BTreeMap<String, String>, max: usize) -> Result<usize> {
    // Per character, the number of texts using it.
    let mut uses: BTreeMap<char, usize> = BTreeMap::new();
    for s in tx.values() {
        for c in s.chars().collect::<BTreeSet<_>>() {
            if !c.is_whitespace() && !c.is_control() {
                *uses.entry(c).or_default() += 1;
            }
        }
    }
    // Against the chain: pack fonts in order, then the system font.
    let (mut no_pack, mut no_any) = (Vec::new(), Vec::new());
    let mut per_font = vec![0usize; r.pack_fonts()];
    for (&c, &n) in &uses {
        match r.has_glyph(c) {
            (Some(k), _) => per_font[k] += 1,
            (None, Some(true)) => no_pack.push((c, n)),
            (None, _) => no_any.push((c, n)),
        }
    }
    let fmt = |v: &[(char, usize)]| -> String {
        v.iter()
            .take(max.max(40))
            .map(|(c, n)| format!("{c} U+{:04X}×{n}", u32::from(*c)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    writeln!(
        o,
        "glyphs: {} distinct; first chain font with the glyph: {per_font:?} (pack fonts in [fonts] order)",
        uses.len()
    )?;
    writeln!(
        o,
        "  missing in every pack font (system fallback): {} {}",
        no_pack.len(),
        fmt(&no_pack)
    )?;
    writeln!(
        o,
        "  missing in every font (.notdef): {} {}",
        no_any.len(),
        fmt(&no_any)
    )?;
    Ok(no_any.len())
}

// Overflow per site against the visible sprite (the room `render_layout` fits to); unknown keys. Returns the
// unknown-key count.
fn overflow(
    o: &mut String,
    r: &mut Raster,
    pack: &PackText,
    tx: &BTreeMap<String, String>,
    max: usize,
) -> Result<usize> {
    let mut sites: BTreeMap<&'static str, Site> = BTreeMap::new();
    let mut unknown = Vec::new();
    for (k, s) in tx {
        if !key_known(k) {
            unknown.push(k.clone());
            continue;
        }
        let Some((site, align, edge)) = site_of(k) else {
            continue;
        };
        let s = if k.starts_with("builtin/") {
            sample(s)
        } else {
            s.clone()
        };
        let ratio = r.fit_ratio(&s, SIZE, (align, 0.0, edge));
        let e = sites.entry(site.name()).or_default();
        e.n += 1;
        if ratio > 1.0 {
            e.over += 1;
            e.worst.push((ratio, format!("{k} {ratio:.2}: {s}")));
        }
        if ratio > capacity(pack.overflow(site)) {
            e.cut += 1;
        }
    }
    writeln!(
        o,
        "overflow (size {SIZE}, room = visible sprite: 320 dialogue / spell, 512 ending / lists / music / menu):"
    )?;
    for (name, e) in &mut sites {
        let mode = TextSite::ALL
            .into_iter()
            .find(|s| s.name() == *name)
            .map(|s| pack.overflow(s));
        writeln!(
            o,
            "  {name:<10} {:>5} texts, {:>4} over room ({mode:?}), {:>4} cut after fitting",
            e.n, e.over, e.cut
        )?;
        e.worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, s) in e.worst.iter().take(max) {
            writeln!(o, "      {s}")?;
        }
    }
    writeln!(o, "unknown keys: {}", unknown.len())?;
    for k in unknown.iter().take(max) {
        writeln!(o, "  {k}")?;
    }
    Ok(unknown.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples() {
        assert_eq!(sample("%3d/%3d x"), "000/000 x");
        assert_eq!(sample("No.%s %6d 100%%"), "No.Mmmmmmmmmmmm 000000 100%");
    }

    #[test]
    fn unknown_keys_counted() {
        let files = vec![
            (
                "pack.toml".to_string(),
                b"id = \"t\"\nlanguage = \"en\"\n".to_vec(),
            ),
            (
                "text/a.json".to_string(),
                br#"{"msg/msg1a.dat/0/0": "Hi", "bogus/1": "x", "spell/9/name": "Card"}"#.to_vec(),
            ),
        ];
        let s = check(&files, 5).unwrap();
        assert!(s.text.contains("unknown keys: 1"), "{}", s.text);
        assert!(s.text.contains("dialogue"), "{}", s.text);
        assert!(s.errors >= 1);
    }
}
