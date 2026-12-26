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
        out.push_str(&bidi.reorder_line(para, para.range.clone()));
    }
    if out.is_empty() {
        reshaped
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::shape;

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
    fn lam_alef_ligature_forms() {
        let out = shape("الآن");
        // Contains a lam-alef presentation form (U+FEF5..=U+FEFC).
        assert!(
            out.chars().any(|c| matches!(c as u32, 0xFEF5..=0xFEFC)),
            "got: {out}"
        );
    }
}
