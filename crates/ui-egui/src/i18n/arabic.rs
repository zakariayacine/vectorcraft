//! Right-to-left catalogs drawn by egui, which lays text out left to right without the Unicode
//! bidirectional algorithm or OpenType shaping (epaint: "TODO: heed bidi characters"). Until it
//! does, a right-to-left language's catalog is turned into *visual strings* once, when it is
//! parsed: Arabic letters take their joined presentation forms (U+FE70–U+FEFF, which the usual UI
//! fonts carry as glyphs), and each line is put in visual order with UAX #9, mirroring paired
//! punctuation in the right-to-left runs. egui then draws the string as it is and it reads
//! correctly. `{name}` placeholders survive as tokens, so [`super::fmt`] still fills them.
//!
//! This is a stand-in for shaping in the UI toolkit: no kerning or marks positioning, and a
//! value filled into a placeholder keeps its own order (Latin and digits read left to right
//! inside the line, as they should). The document's own text is shaped for real by `crates/text`.

use unicode_bidi::{BidiInfo, Level};

/// The visual string egui draws for the logical text `s` of a right-to-left catalog.
pub fn visual(s: &str) -> String {
    let (protected, holes) = protect(s);
    let joined = join(&protected);
    let mut out = String::with_capacity(joined.len());
    for (i, line) in joined.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&reorder(line));
    }
    restore(&out, &holes)
}

/// Private-use characters stand in for `{name}` placeholders while shaping: they are strong
/// left-to-right, so a value filled in later sits where a Latin word would.
const HOLE_BASE: u32 = 0xE000;
const MAX_HOLES: usize = 256;

fn protect(s: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(s.len());
    let mut holes = Vec::new();
    let mut rest = s;
    while let Some(a) = rest.find('{') {
        let Some(after) = rest.get(a + 1..) else { break };
        let Some(b) = after.find('}').filter(|b| !after.get(..*b).unwrap_or("").contains(['{', '\n'])) else { break };
        let (Some(head), Some(hole), Some(tail)) = (rest.get(..a), rest.get(a..a + b + 2), rest.get(a + b + 2..)) else { break };
        out.push_str(head);
        if holes.len() >= MAX_HOLES {
            out.push_str(hole);
        } else {
            out.push(char::from_u32(HOLE_BASE + holes.len() as u32).unwrap_or('{'));
            holes.push(hole.to_string());
        }
        rest = tail;
    }
    out.push_str(rest);
    (out, holes)
}

fn restore(s: &str, holes: &[String]) -> String {
    if holes.is_empty() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + holes.len() * 8);
    for c in s.chars() {
        match (c as u32).checked_sub(HOLE_BASE).and_then(|i| holes.get(i as usize)) {
            Some(hole) => out.push_str(hole),
            None => out.push(c),
        }
    }
    out
}

/// How a character joins its neighbours (Unicode `ArabicShaping.txt`, reduced to the letters the
/// catalog uses: Arabic, Persian and Urdu additions, tatweel).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joining {
    /// Joins on both sides (most letters, tatweel).
    Dual,
    /// Joins only to the letter before it (alef, dal, reh, waw…).
    Right,
    /// Skipped when looking for the neighbour (combining marks).
    Transparent,
    /// Everything else: breaks the connection.
    None,
}

/// A letter's presentation forms: the isolated form's code point, and whether it has initial and
/// medial forms too (dual-joining: isolated, final, initial, medial in a row) or only a final one.
fn forms(c: char) -> Option<(u32, bool)> {
    Some(match c {
        'ء' => (0xFE80, false),
        'آ' => (0xFE81, false),
        'أ' => (0xFE83, false),
        'ؤ' => (0xFE85, false),
        'إ' => (0xFE87, false),
        'ئ' => (0xFE89, true),
        'ا' => (0xFE8D, false),
        'ب' => (0xFE8F, true),
        'ة' => (0xFE93, false),
        'ت' => (0xFE95, true),
        'ث' => (0xFE99, true),
        'ج' => (0xFE9D, true),
        'ح' => (0xFEA1, true),
        'خ' => (0xFEA5, true),
        'د' => (0xFEA9, false),
        'ذ' => (0xFEAB, false),
        'ر' => (0xFEAD, false),
        'ز' => (0xFEAF, false),
        'س' => (0xFEB1, true),
        'ش' => (0xFEB5, true),
        'ص' => (0xFEB9, true),
        'ض' => (0xFEBD, true),
        'ط' => (0xFEC1, true),
        'ظ' => (0xFEC5, true),
        'ع' => (0xFEC9, true),
        'غ' => (0xFECD, true),
        'ف' => (0xFED1, true),
        'ق' => (0xFED5, true),
        'ك' => (0xFED9, true),
        'ل' => (0xFEDD, true),
        'م' => (0xFEE1, true),
        'ن' => (0xFEE5, true),
        'ه' => (0xFEE9, true),
        'و' => (0xFEED, false),
        'ى' => (0xFEEF, false),
        'ي' => (0xFEF1, true),
        // Persian and Urdu letters (Arabic Presentation Forms-A).
        'پ' => (0xFB56, true),
        'چ' => (0xFB7A, true),
        'ژ' => (0xFB8A, false),
        'ک' => (0xFB8E, true),
        'گ' => (0xFB92, true),
        'ی' => (0xFBFC, true),
        _ => return None,
    })
}

fn joining(c: char) -> Joining {
    match c {
        '\u{640}' => Joining::Dual,
        '\u{610}'..='\u{61A}' | '\u{64B}'..='\u{65F}' | '\u{670}' | '\u{6D6}'..='\u{6ED}' | '\u{200D}' => Joining::Transparent,
        _ => match forms(c) {
            Some((_, true)) => Joining::Dual,
            Some((_, false)) => Joining::Right,
            None => Joining::None,
        },
    }
}

/// Lam followed by an alef is one ligature glyph.
fn lam_alef(alef: char) -> Option<u32> {
    Some(match alef {
        'آ' => 0xFEF5,
        'أ' => 0xFEF7,
        'إ' => 0xFEF9,
        'ا' => 0xFEFB,
        _ => return None,
    })
}

/// Every Arabic letter in its contextual form (logical order in, logical order out).
fn join(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let next_letter = |from: usize| chars.get(from..).and_then(|rest| rest.iter().find(|c| joining(**c) != Joining::Transparent).copied());
    let mut out = String::with_capacity(s.len());
    // Does the letter before connect to this one (it joins on its left)?
    let mut prev_joins = false;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let j = joining(c);
        if j == Joining::Transparent {
            out.push(c);
            i += 1;
            continue;
        }
        let Some((iso, dual)) = forms(c) else {
            out.push(c);
            prev_joins = j == Joining::Dual && c == '\u{640}';
            i += 1;
            continue;
        };
        // Lam-alef: the lam and the alef after it become one glyph.
        if c == 'ل'
            && let Some(alef) = next_letter(i + 1)
            && let Some(lig) = lam_alef(alef)
        {
            out.push(char::from_u32(lig + u32::from(prev_joins)).unwrap_or(c));
            // Marks between the lam and the alef come after the ligature.
            i += 1;
            while let Some(&m) = chars.get(i)
                && joining(m) == Joining::Transparent
            {
                out.push(m);
                i += 1;
            }
            i += 1; // the alef
            prev_joins = false;
            continue;
        }
        let next_joins = dual && next_letter(i + 1).is_some_and(|n| matches!(joining(n), Joining::Dual | Joining::Right));
        let form = match (prev_joins, next_joins) {
            (false, false) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (true, true) => 3,
        };
        out.push(char::from_u32(iso + form).unwrap_or(c));
        prev_joins = dual;
        i += 1;
    }
    out
}

/// Paired punctuation drawn mirrored in a right-to-left run.
fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        _ => c,
    }
}

/// One line in visual order for a right-to-left paragraph: its runs from right to left, each
/// right-to-left run's characters reversed and mirrored, left-to-right runs (Latin, digits) as
/// they are.
fn reorder(line: &str) -> String {
    let bidi = BidiInfo::new(line, Some(Level::rtl()));
    let Some(para) = bidi.paragraphs.first() else { return line.to_string() };
    let (levels, runs) = bidi.visual_runs(para, para.range.clone());
    let mut out = String::with_capacity(line.len());
    for run in runs {
        let Some(seg) = line.get(run.clone()) else { return line.to_string() };
        let rtl = levels.get(run.start).is_some_and(|l| l.is_rtl());
        if rtl {
            out.extend(seg.chars().rev().map(mirror));
        } else {
            out.push_str(seg);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_take_their_joined_forms() {
        // ملف (file): meem initial, lam medial, feh final.
        assert_eq!(join("ملف"), "\u{FEE3}\u{FEE0}\u{FED2}");
        // ادوات: alef, dal and waw join only to the letter before them.
        assert_eq!(join("أدوات"), "\u{FE83}\u{FEA9}\u{FEED}\u{FE8D}\u{FE95}");
        // A lone letter and a letter after a non-joining one are isolated.
        assert_eq!(join("ب"), "\u{FE8F}");
        assert_eq!(join("د ب"), "\u{FEA9} \u{FE8F}");
        // Marks are transparent: the letters around them still join.
        assert_eq!(join("بَت"), "\u{FE91}\u{64E}\u{FE96}");
    }

    #[test]
    fn lam_alef_is_one_glyph() {
        assert_eq!(join("لا"), "\u{FEFB}");
        assert_eq!(join("الا"), "\u{FE8D}\u{FEFB}", "an alef does not join to its left: the lam-alef after it is isolated");
        assert_eq!(join("بلا"), "\u{FE91}\u{FEFC}");
        assert_eq!(join("إلى"), "\u{FE87}\u{FEDF}\u{FEF0}");
    }

    #[test]
    fn lines_come_out_in_visual_order() {
        let v = visual("ملف");
        assert_eq!(v, "\u{FED2}\u{FEE0}\u{FEE3}");
        // A Latin word keeps its order inside the reversed line, on the left (the end).
        let v = visual("فتح SVG");
        assert!(v.starts_with("SVG "), "{v:?}");
        assert!(v.ends_with("\u{FED3}"), "the initial feh of فتح, drawn at the right end: {v:?}");
        // Digits read left to right; the trailing ellipsis of a command ends up on the left.
        let v = visual("عرض 12…");
        assert!(v.starts_with("…12 "), "{v:?}");
        // Brackets are mirrored in the right-to-left run.
        let v = visual("(ملف)");
        assert_eq!(v.chars().next(), Some('('), "{v:?}");
        assert_eq!(v.chars().last(), Some(')'), "{v:?}");
        // Several lines keep their breaks.
        assert_eq!(visual("ملف\nملف").split('\n').count(), 2);
        // English is unchanged.
        assert_eq!(visual("Essentials"), "Essentials");
    }

    #[test]
    fn placeholders_survive_as_tokens() {
        let v = visual("{count} ملف");
        assert!(v.contains("{count}"), "{v:?}");
        assert!(v.starts_with("\u{FED2}\u{FEE0}\u{FEE3} "), "the Arabic word reads first (on the right): {v:?}");
        let v = visual("تعذر فتح {name}: {e}");
        assert!(v.contains("{name}") && v.contains("{e}"), "{v:?}");
        assert_eq!(super::super::fmt(&v, &[("name", "a.svg"), ("e", "x")]).matches("a.svg").count(), 1);
        // A brace that isn't a placeholder is just a character.
        assert_eq!(visual("{"), "}");
    }
}
