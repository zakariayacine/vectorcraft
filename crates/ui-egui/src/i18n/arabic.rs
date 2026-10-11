//! Right-to-left catalogs drawn by egui. egui 0.36 shapes each run of text with HarfBuzz
//! (`harfrust`) and guesses a run's direction from its script, so a run of Arabic letters comes
//! out joined and in visual order on its own. What it doesn't do is the Unicode bidirectional
//! algorithm across runs: in "ألوان CMYK" the Latin word would land on the right of the Arabic
//! one, and in "تحديد الكل" the first word on the left. (A run, to egui, is a stretch of text drawn
//! with one font face: the Arabic letters from the Arabic fallback face, spaces, digits and Latin
//! from the UI font, so words and the spaces between them are separate runs.)
//!
//! So a right-to-left language's catalog is put in *visual order* once, when it is parsed: UAX #9
//! resolves each line's embedding levels with a right-to-left base, the runs are laid out from
//! right to left, paired punctuation in the right-to-left runs is mirrored, and each stretch of
//! Arabic letters is kept in logical order for HarfBuzz to join and reverse. egui then draws the
//! string left to right and it reads correctly. `{name}` placeholders survive as tokens, so
//! [`super::fmt`] still fills them (a value keeps its own order, as a Latin word inside the line
//! should). The document's own text is shaped and reordered for real by `crates/text`.

use unicode_bidi::{BidiInfo, Level};

/// The visual string egui draws for the logical text `s` of a right-to-left catalog.
pub fn visual(s: &str) -> String {
    let (protected, holes) = protect(s);
    let mut out = String::with_capacity(protected.len());
    for (i, line) in protected.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&reorder(line));
    }
    restore(&out, &holes)
}

/// Private-use characters stand in for `{name}` placeholders while reordering: they are strong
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

/// Paired punctuation drawn mirrored in a right-to-left run (HarfBuzz mirrors the ones it shapes
/// right to left; these are the ones the UI font draws left to right between the Arabic runs).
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

/// A letter, mark or tatweel HarfBuzz joins and reverses as part of an Arabic-script run.
fn joins(c: char) -> bool {
    matches!(c, '\u{620}'..='\u{65F}' | '\u{66E}'..='\u{6D5}' | '\u{6D6}'..='\u{6ED}' | '\u{6EE}' | '\u{6EF}' | '\u{6FA}'..='\u{6FF}' | '\u{750}'..='\u{77F}' | '\u{8A0}'..='\u{8FF}')
}

/// One line in visual order for a right-to-left paragraph: its runs from right to left, each
/// right-to-left run's characters reversed and mirrored, left-to-right runs (Latin, digits) as
/// they are; then every stretch of Arabic letters put back in logical order, which is what
/// HarfBuzz expects (it joins the letters and reverses the stretch itself).
fn reorder(line: &str) -> String {
    let bidi = BidiInfo::new(line, Some(Level::rtl()));
    let Some(para) = bidi.paragraphs.first() else { return line.to_string() };
    let (levels, runs) = bidi.visual_runs(para, para.range.clone());
    let mut out: Vec<char> = Vec::with_capacity(line.len());
    for run in runs {
        let Some(seg) = line.get(run.clone()) else { return line.to_string() };
        let rtl = levels.get(run.start).is_some_and(|l| l.is_rtl());
        if rtl {
            out.extend(seg.chars().rev().map(mirror));
        } else {
            out.extend(seg.chars());
        }
    }
    let mut i = 0;
    while i < out.len() {
        if !out.get(i).is_some_and(|c| joins(*c)) {
            i += 1;
            continue;
        }
        let mut j = i;
        while out.get(j).is_some_and(|c| joins(*c)) {
            j += 1;
        }
        if let Some(stretch) = out.get_mut(i..j) {
            stretch.reverse();
        }
        i = j;
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_stays_as_typed_for_harfbuzz() {
        // One Arabic run: HarfBuzz joins and reverses it, so the string is unchanged.
        assert_eq!(visual("ملف"), "ملف");
        assert_eq!(visual("بَت"), "بَت", "marks stay after their base");
        assert_eq!(visual("Essentials"), "Essentials");
    }

    #[test]
    fn runs_come_out_in_visual_order() {
        // Words swap places: the first word of the line goes to the right (the end).
        assert_eq!(visual("تحديد الكل"), "الكل تحديد");
        assert_eq!(visual("حفظ باسم…"), "…باسم حفظ", "the trailing ellipsis ends up on the left");
        // A Latin word keeps its order and lands on the left; digits too.
        assert_eq!(visual("فتح SVG"), "SVG فتح");
        assert_eq!(visual("ألوان CMYK"), "CMYK ألوان");
        assert_eq!(visual("عرض 12…"), "…12 عرض");
        assert_eq!(visual("VectorCraft على GitHub"), "GitHub على VectorCraft");
        // Brackets drawn by the UI font are mirrored.
        assert_eq!(visual("(ملف)"), "(ملف)");
        assert_eq!(visual("ملف (قديم)"), "(قديم) ملف");
        // Several lines keep their breaks.
        assert_eq!(visual("ملف\nتحديد الكل"), "ملف\nالكل تحديد");
    }

    #[test]
    fn placeholders_survive_as_tokens() {
        assert_eq!(visual("{count} ملف"), "ملف {count}");
        let v = visual("تعذر فتح {name}: {e}");
        assert!(v.contains("{name}") && v.contains("{e}"), "{v:?}");
        assert_eq!(super::super::fmt(&v, &[("name", "a.svg"), ("e", "x")]).matches("a.svg").count(), 1);
        // A brace that isn't a placeholder is just a character.
        assert_eq!(visual("{"), "}");
    }
}
