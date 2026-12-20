//! Display-text payloads and printf formatting: the Shift-JIS bytes the original renders.

use crate::formats::sjis;
pub use crate::formats::sjis::SjisString;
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
        Self::new(sjis::encode(s))
    }
}

impl Builtin {
    // The literal as a text.
    pub fn txt(self) -> Text {
        Text::new_str(self.text())
    }

    // The printf format filled with `args` (`sprintf`).
    pub fn fmt(self, args: &[FmtArg]) -> Text {
        Text::new(SjisString(sprintf(sjis::encode(self.text()).as_bytes(), args)))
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

#[cfg(test)]
mod tests {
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
            assert_eq!(sjis::encode(b.text()).decode(), b.text(), "{b:?}");
        }
    }
}
