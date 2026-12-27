//! Arabic text shaping for egui, which has no bidi/shaping engine:
//! without this, Arabic renders unjoined and in logical (reversed
//! visual) order. Pipeline: arabic_reshaper turns letters into their
//! joined presentation forms, then unicode-bidi reorders runs into
//! visual order. Numbers and Latin runs keep their internal order.

use arabic_reshaper::ArabicReshaper;
use unicode_bidi::BidiInfo;

fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF
            | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
    })
}

/// Return `s` ready to draw left-to-right in egui. Strings without
/// Arabic pass through unchanged.
pub fn shape(s: &str) -> String {
    if !has_arabic(s) {
        return s.to_owned();
    }
    let reshaped = ArabicReshaper::default().reshape(s);
    let bidi = BidiInfo::new(&reshaped, None);
    let mut out = String::with_capacity(reshaped.len());
    for (i, para) in bidi.paragraphs.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        // Paragraph ranges include the trailing newline, and
        // reordering an RTL paragraph drags it to the front —
        // strip it and let the join above re-add exactly one.
        let range = para.range.clone();
        let text = &reshaped[range.clone()];
        let end = range.start + text.trim_end_matches(['\n', '\r']).len();
        out.push_str(&bidi.reorder_line(para, range.start..end));
    }
    if out.is_empty() {
        reshaped
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{has_arabic, shape};

    fn codepoints(s: &str) -> Vec<u32> {
        s.chars().map(|c| c as u32).collect()
    }

    #[test]
    fn non_arabic_unchanged() {
        assert_eq!(shape("Nothing playing"), "Nothing playing");
        assert_eq!(shape("30 min"), "30 min");
    }

    #[test]
    fn water_reminder_joined_and_visual_order() {
        // "اشرب مية" -> visual order presentation forms:
        // ة(final) ي(medial) م(initial) space ب(final) ر(medial) ش(medial) ا(isolated)
        assert_eq!(
            codepoints(&shape("اشرب مية")),
            vec![0xFE94, 0xFEF4, 0xFEE3, 0x0020, 0xFE8F, 0xFEAE, 0xFEB7, 0xFE8D]
        );
    }

    #[test]
    fn digits_keep_order_inside_arabic() {
        let out = shape("اشرب مية كل 30 دقيقة");
        assert!(out.contains("30"), "digits must not reverse: {out}");
        assert!(!out.contains("03"));
        // No unshaped base Arabic letters remain (all presentation forms).
        assert!(
            out.chars().all(|c| !matches!(c as u32, 0x0621..=0x064A)),
            "unjoined letters remain: {out}"
        );
    }

    #[test]
    fn checkmark_moves_to_visual_left() {
        // "شربت ✓": in RTL reading the check comes after the word,
        // so visually it sits on the left.
        let out = shape("شربت ✓");
        assert!(out.starts_with('✓'), "got: {out}");
    }

    #[test]
    fn detects_arabic_blocks_only() {
        assert!(has_arabic("اشرب"));
        assert!(has_arabic("mixed اشرب text"));
        assert!(has_arabic("\u{0750}")); // Arabic Supplement
        assert!(has_arabic("\u{08A0}")); // Arabic Extended-A
        assert!(has_arabic("\u{FE8D}")); // presentation form
        assert!(!has_arabic(""));
        assert!(!has_arabic("Hello 123 ✓ 🎵"));
        assert!(!has_arabic("שלום")); // Hebrew is not shaped here
    }

    #[test]
    fn empty_and_passthrough_inputs() {
        assert_eq!(shape(""), "");
        assert_eq!(shape("  \n  "), "  \n  ");
        assert_eq!(shape("🎵 12:30"), "🎵 12:30");
    }

    #[test]
    fn multiline_arabic_keeps_line_breaks() {
        let out = shape("اشرب مية\nاشرب مية");
        assert_eq!(out.matches('\n').count(), 1, "got: {out}");
        let (first, second) = out.split_once('\n').unwrap();
        assert_eq!(first, second);
        assert!(!first.is_empty());
    }

    #[test]
    fn latin_runs_survive_inside_arabic() {
        let out = shape("اشرب مية Spotify الآن");
        assert!(out.contains("Spotify"), "got: {out}");
        assert!(
            out.chars().all(|c| !matches!(c as u32, 0x0621..=0x064A)),
            "unjoined letters remain: {out}"
        );
    }

    #[test]
    fn lam_alef_ligature_forms() {
        let out = shape("الآن");
        // Contains a lam-alef presentation form (U+FEF5..=U+FEFC).
        assert!(
            out.chars().any(|c| matches!(c as u32, 0xFEF5..=0xFEFC)),
            "got: {out}"
        );
    }
}
