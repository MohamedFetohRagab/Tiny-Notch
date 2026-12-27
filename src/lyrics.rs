//! Synced lyrics from LRCLIB (https://lrclib.net), the same free
//! source the wyspa/Ripple Island design uses. Opt-out in
//! Settings > Music ("Show lyrics"); when off, no request is
//! made. Any failure is silent: the music page just shows no
//! lyric lines. Only track title/artist/album/duration are sent.

use std::sync::mpsc::Sender;

// Bounds for untrusted LRCLIB responses (audit S-1). A real
// song is a few hundred short lines; anything past these caps
// is treated as garbage and truncated/ignored, never trusted
// to size allocations or loops.
const MAX_LRC_BYTES: usize = 256 * 1024;
const MAX_LYRIC_LINES: usize = 2_000;
const MAX_STAMPS_PER_LINE: usize = 16;
const MAX_LINE_CHARS: usize = 512;
const MAX_PLAIN_LINES: usize = 2_000;
const MAX_SEARCH_HITS: usize = 100;
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;
const MAX_TERM_CHARS: usize = 1_024;

/// First `max_chars` chars of `s` (char-boundary safe).
fn truncate_chars(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

/// `s` cut to at most `max_bytes`, on a char boundary.
fn truncate_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[derive(Clone, Debug, PartialEq)]
pub struct LyricLine {
    pub at_secs: f64,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Lyrics {
    /// Track identity this result belongs to (title|artist).
    pub key: String,
    pub synced: Vec<LyricLine>,
    /// Plain (unsynced) lines when no synced version exists.
    pub plain: Vec<String>,
}

impl Lyrics {
    /// Current + next line at `pos_secs`. Synced lines use their
    /// timestamps; plain lines are spread evenly over the track
    /// as a rough guide.
    pub fn current_next(&self, pos_secs: f64, duration_secs: f64) -> (Option<&str>, Option<&str>) {
        if !self.synced.is_empty() {
            let n = self.synced.partition_point(|l| l.at_secs <= pos_secs);
            let cur = n.checked_sub(1).map(|i| self.synced[i].text.as_str());
            let next = self.synced.get(n).map(|l| l.text.as_str());
            // Skip empty current (instrumental gap): show next only.
            return match cur {
                Some(t) if !t.trim().is_empty() => (Some(t), next.filter(|t| !t.trim().is_empty())),
                _ => (None, next.filter(|t| !t.trim().is_empty())),
            };
        }
        if !self.plain.is_empty() && duration_secs > 1.0 {
            let frac = (pos_secs / duration_secs).clamp(0.0, 0.999);
            let i = (frac * self.plain.len() as f64) as usize;
            return (
                self.plain.get(i).map(|s| s.as_str()),
                self.plain.get(i + 1).map(|s| s.as_str()),
            );
        }
        (None, None)
    }
}

pub fn track_key(title: &str, artist: &str) -> String {
    format!(
        "{}|{}",
        title.trim().to_lowercase(),
        artist.trim().to_lowercase()
    )
}

/// Parse LRC "[mm:ss.xx] text" lines (several stamps per line
/// allowed); metadata tags like [ar:...] are ignored.
pub fn parse_lrc(s: &str) -> Vec<LyricLine> {
    let s = truncate_bytes(s, MAX_LRC_BYTES);
    let mut out = Vec::new();
    for raw in s.strip_prefix('\u{feff}').unwrap_or(s).lines() {
        if out.len() >= MAX_LYRIC_LINES {
            break;
        }
        let mut rest = raw.trim_start();
        let mut stamps = Vec::new();
        while let Some(after) = rest.strip_prefix('[') {
            let Some(end) = after.find(']') else { break };
            match parse_stamp(&after[..end]) {
                // Consume every stamp, keep only the first few:
                // a line repeating one chorus stamp is normal,
                // thousands of stamps on one line is not.
                Some(secs) => {
                    if stamps.len() < MAX_STAMPS_PER_LINE {
                        stamps.push(secs);
                    }
                }
                None => break,
            }
            rest = after[end + 1..].trim_start();
        }
        let text = truncate_chars(rest.trim(), MAX_LINE_CHARS);
        for at_secs in stamps {
            if out.len() >= MAX_LYRIC_LINES {
                break;
            }
            out.push(LyricLine {
                at_secs,
                text: text.clone(),
            });
        }
    }
    out.sort_by(|a, b| a.at_secs.total_cmp(&b.at_secs));
    out
}

fn parse_stamp(t: &str) -> Option<f64> {
    let (mm, rest) = t.split_once(':')?;
    // Digit-count caps first: an unbounded minute field parses
    // to a huge/infinite f64 and poisons sorting and lookup.
    if mm.is_empty() || mm.len() > 4 || !mm.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mm: f64 = mm.parse().ok()?;
    let (ss, frac) = rest.split_once('.').unwrap_or((rest, ""));
    if ss.is_empty() || ss.len() > 2 || !ss.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let ss: f64 = ss.parse().ok()?;
    if ss >= 60.0 || frac.len() > 6 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let frac_secs = if frac.is_empty() {
        0.0
    } else {
        let digits = &frac[..frac.len().min(3)];
        digits.parse::<f64>().ok()? / 10f64.powi(digits.len() as i32)
    };
    let total = mm * 60.0 + ss + frac_secs;
    total.is_finite().then_some(total)
}

const TITLE_NOISE: [&str; 6] = ["official", "video", "audio", "lyric", "visuali", "remaster"];

fn strip_noise(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[i] == b'(' { ')' } else { ']' };
        let Some(j) = rest[i..].find(close) else {
            break;
        };
        let inner = rest[i + 1..i + j].to_lowercase();
        out.push_str(&rest[..i]);
        if !TITLE_NOISE.iter().any(|w| inner.contains(w)) {
            out.push_str(&rest[i..=i + j]);
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Song/artist from a video-style title ("Artist - Song
/// (Official Video)", channel "ArtistVEVO") for a second try.
pub fn clean_terms(title: &str, artist: &str) -> (String, String) {
    // Media metadata is not trusted to be short; cap before the
    // bracket scan in strip_noise so it stays cheap.
    let title = truncate_chars(title, MAX_TERM_CHARS);
    let artist = truncate_chars(artist, MAX_TERM_CHARS);
    let mut t = strip_noise(&title);
    if let Some((left, _)) = t.split_once(" | ") {
        t = left.trim().to_string();
    }
    let mut a = artist.trim().trim_end_matches(" - Topic").to_string();
    if a.len() > 4 && a.to_ascii_lowercase().ends_with("vevo") {
        a.truncate(a.len() - 4);
        a = a.trim().to_string();
    }
    if let Some((left, right)) = [" - ", " – ", " — "]
        .iter()
        .filter_map(|sep| t.split_once(sep))
        .min_by_key(|(left, _)| left.len())
    {
        if !left.trim().is_empty() && !right.trim().is_empty() {
            a = left.trim().to_string();
            t = right.trim().to_string();
        }
    }
    (t, a)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn lyrics_from_json(v: &serde_json::Value, key: &str) -> Option<Lyrics> {
    let synced = v
        .get("syncedLyrics")
        .and_then(|s| s.as_str())
        .map(parse_lrc)
        .unwrap_or_default();
    let plain: Vec<String> = v
        .get("plainLyrics")
        .and_then(|s| s.as_str())
        .map(|s| {
            truncate_bytes(s, MAX_LRC_BYTES)
                .lines()
                .map(|l| truncate_chars(l.trim(), MAX_LINE_CHARS))
                .filter(|l| !l.is_empty())
                .take(MAX_PLAIN_LINES)
                .collect()
        })
        .unwrap_or_default();
    if synced.is_empty() && plain.is_empty() {
        None
    } else {
        Some(Lyrics {
            key: key.to_string(),
            synced,
            plain,
        })
    }
}

/// Pick the best search hit: synced first, duration within 5s
/// when both sides know it.
fn pick_hit(hits: &[serde_json::Value], duration_secs: f64, key: &str) -> Option<Lyrics> {
    let hits = &hits[..hits.len().min(MAX_SEARCH_HITS)];
    let close = |h: &&serde_json::Value| {
        let d = h.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0);
        duration_secs <= 1.0 || d <= 0.0 || (d - duration_secs).abs() <= 5.0
    };
    let has_synced = |h: &&serde_json::Value| {
        h.get("syncedLyrics")
            .and_then(|s| s.as_str())
            .is_some_and(|s| !s.trim().is_empty())
    };
    hits.iter()
        .filter(close)
        .find(has_synced)
        .or_else(|| hits.iter().find(close))
        .or_else(|| hits.iter().find(has_synced))
        .and_then(|h| lyrics_from_json(h, key))
}

/// Fetch lyrics on a background thread; result (possibly empty)
/// is sent back tagged with the track key so stale results for
/// a previous song are dropped by the caller.
pub fn spawn_fetch(
    tx: Sender<Lyrics>,
    title: String,
    artist: String,
    album: String,
    duration_secs: f64,
) {
    let key = track_key(&title, &artist);
    std::thread::spawn(move || {
        let result =
            fetch_blocking(&title, &artist, &album, duration_secs, &key).unwrap_or_else(|| {
                Lyrics {
                    key: key.clone(),
                    ..Default::default()
                }
            });
        let _ = tx.send(result);
    });
}

#[cfg(windows)]
fn fetch_blocking(
    title: &str,
    artist: &str,
    album: &str,
    duration_secs: f64,
    key: &str,
) -> Option<Lyrics> {
    use windows::core::HSTRING;
    use windows::Foundation::Uri;
    use windows::Web::Http::Filters::{
        HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior,
        HttpCookieUsageBehavior,
    };
    use windows::Web::Http::HttpClient;
    // Bound what goes into request URLs; metadata lengths and
    // durations come from the media session, not from us.
    let title = truncate_chars(title, MAX_TERM_CHARS);
    let artist = truncate_chars(artist, MAX_TERM_CHARS);
    let album = truncate_chars(album, MAX_TERM_CHARS);
    let duration_secs = if duration_secs.is_finite() {
        duration_secs.clamp(0.0, 24.0 * 3600.0)
    } else {
        0.0
    };
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    let filter = HttpBaseProtocolFilter::new().ok()?;
    let _ = filter.SetAllowUI(false);
    let _ = filter.SetAutomaticDecompression(false);
    let _ = filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies);
    if let Ok(cache) = filter.CacheControl() {
        let _ = cache.SetReadBehavior(HttpCacheReadBehavior::NoCache);
        let _ = cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache);
    }
    let client = HttpClient::Create(&filter).ok()?;
    if let Ok(headers) = client.DefaultRequestHeaders() {
        if let Ok(ua) = headers.UserAgent() {
            let _ = ua.TryParseAdd(&HSTRING::from("TinyNotch"));
        }
    }
    let get_json = |url: &str| -> Option<serde_json::Value> {
        let uri = Uri::CreateUri(&HSTRING::from(url)).ok()?;
        let resp = client.GetAsync(&uri).ok()?.get().ok()?;
        if !resp.IsSuccessStatusCode().ok()? {
            return None;
        }
        let body = resp.Content().ok()?.ReadAsStringAsync().ok()?.get().ok()?;
        let body = body.to_string_lossy();
        if body.len() > MAX_JSON_BYTES {
            return None;
        }
        serde_json::from_str(&body).ok()
    };
    let base = "https://lrclib.net/api";
    // 1) Exact match with album + duration.
    if duration_secs > 1.0 {
        let url = format!(
            "{base}/get?artist_name={}&track_name={}&album_name={}&duration={}",
            url_encode(&artist),
            url_encode(&title),
            url_encode(&album),
            duration_secs.round() as u64
        );
        if let Some(found) = get_json(&url).and_then(|v| lyrics_from_json(&v, key)) {
            return Some(found);
        }
    }
    // 2) Search by title/artist, then 3) cleaned video title.
    for (t, a) in [
        (title.clone(), artist.clone()),
        clean_terms(&title, &artist),
    ] {
        if t.is_empty() || a.is_empty() {
            continue;
        }
        let url = format!(
            "{base}/search?artist_name={}&track_name={}",
            url_encode(&a),
            url_encode(&t)
        );
        if let Some(serde_json::Value::Array(hits)) = get_json(&url) {
            if let Some(found) = pick_hit(&hits, duration_secs, key) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn fetch_blocking(
    _title: &str,
    _artist: &str,
    _album: &str,
    _duration_secs: f64,
    _key: &str,
) -> Option<Lyrics> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_stamps_and_ignores_metadata() {
        let lines = parse_lrc("[ar:Someone]\n[00:12.50][01:02]Chorus\n[00:05.1] Verse");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "Verse");
        assert!((lines[0].at_secs - 5.1).abs() < 0.001);
        assert_eq!(lines[1].text, "Chorus");
        assert!((lines[2].at_secs - 62.0).abs() < 0.001);
    }

    #[test]
    fn current_next_synced_and_plain() {
        let l = Lyrics {
            key: "k".into(),
            synced: parse_lrc("[00:01]one\n[00:05]two\n[00:09]three"),
            plain: vec![],
        };
        assert_eq!(l.current_next(0.5, 12.0), (None, Some("one")));
        assert_eq!(l.current_next(6.0, 12.0), (Some("two"), Some("three")));
        let p = Lyrics {
            key: "k".into(),
            synced: vec![],
            plain: vec!["a".into(), "b".into()],
        };
        assert_eq!(p.current_next(8.0, 10.0), (Some("b"), None));
    }

    #[test]
    fn rejects_malformed_and_absurd_stamps() {
        for bad in [
            "[99999:00]too many minute digits",
            "[99999999999999999999:00]would overflow to inf",
            "[00:60]seconds out of range",
            "[00:99]seconds out of range",
            "[00:123]too many second digits",
            "[-1:00]negative",
            "[00:-5]negative seconds",
            "[00:05.1234567]fraction too long",
            "[00:05.x]non-digit fraction",
            "[:05]no minutes",
            "[05:]no seconds",
            "[ab:cd]not numbers",
            "[00:05 unclosed bracket",
            "no stamps at all",
            "",
        ] {
            assert!(parse_lrc(bad).is_empty(), "should reject: {bad}");
        }
        assert_eq!(parse_stamp("00:00"), Some(0.0));
        assert_eq!(parse_stamp("5:5.5"), Some(305.5));
        assert!((parse_stamp("9999:59.999").unwrap() - 599_999.999).abs() < 0.001);
        assert!(parse_stamp("00:05.").is_some());
    }

    #[test]
    fn caps_stamps_lines_and_text() {
        // 100 stamps on one line: only the first few are kept,
        // and the text after them is still found.
        let many_stamps = format!("{}chorus", "[00:01]".repeat(100));
        let lines = parse_lrc(&many_stamps);
        assert_eq!(lines.len(), MAX_STAMPS_PER_LINE);
        assert!(lines.iter().all(|l| l.text == "chorus"));

        // Total line cap.
        let many_lines = "[00:01]line\n".repeat(MAX_LYRIC_LINES + 500);
        assert_eq!(parse_lrc(&many_lines).len(), MAX_LYRIC_LINES);

        // Oversize input is cut, not parsed whole.
        let huge = format!("[00:01]{}\n[00:02]after", "x".repeat(MAX_LRC_BYTES));
        let lines = parse_lrc(&huge);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text.chars().count(), MAX_LINE_CHARS);

        // Text truncation is char-boundary safe (Arabic + emoji).
        let wide = format!("[00:01]{}", "🎵اشرب".repeat(300));
        let lines = parse_lrc(&wide);
        assert_eq!(lines[0].text.chars().count(), MAX_LINE_CHARS);
    }

    #[test]
    fn bom_crlf_and_gap_lines() {
        let lines = parse_lrc("\u{feff}[00:01]one\r\n[00:03]\r\n[00:05]two\r\n");
        assert_eq!(lines.len(), 3);
        let l = Lyrics {
            key: "k".into(),
            synced: lines,
            plain: vec![],
        };
        // Empty line = instrumental gap: current hidden, next shown.
        assert_eq!(l.current_next(3.5, 10.0), (None, Some("two")));
        assert_eq!(l.current_next(99.0, 10.0), (Some("two"), None));
        assert_eq!(l.current_next(-1.0, 10.0), (None, Some("one")));
    }

    #[test]
    fn plain_fallback_guards() {
        let p = Lyrics {
            key: "k".into(),
            synced: vec![],
            plain: vec!["a".into(), "b".into()],
        };
        assert_eq!(p.current_next(0.0, 0.0), (None, None));
        assert_eq!(p.current_next(0.0, f64::NAN), (None, None));
        assert_eq!(p.current_next(-5.0, 10.0), (Some("a"), Some("b")));
        assert_eq!(p.current_next(500.0, 10.0), (Some("b"), None));
        assert_eq!(Lyrics::default().current_next(1.0, 10.0), (None, None));
    }

    #[test]
    fn json_extraction_is_capped() {
        let plain = (0..MAX_PLAIN_LINES + 100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let v = serde_json::json!({ "plainLyrics": plain });
        let got = lyrics_from_json(&v, "k").unwrap();
        assert_eq!(got.plain.len(), MAX_PLAIN_LINES);

        let v = serde_json::json!({ "syncedLyrics": "[00:01]hi", "plainLyrics": "hi" });
        let got = lyrics_from_json(&v, "k").unwrap();
        assert_eq!(got.synced.len(), 1);
        assert_eq!(got.key, "k");

        // Wrong types / empty payloads yield None, never panic.
        for v in [
            serde_json::json!(null),
            serde_json::json!({}),
            serde_json::json!({ "syncedLyrics": 42, "plainLyrics": ["x"] }),
            serde_json::json!({ "syncedLyrics": "  ", "plainLyrics": "\n\n" }),
        ] {
            assert!(lyrics_from_json(&v, "k").is_none());
        }
    }

    #[test]
    fn pick_hit_prefers_synced_within_duration() {
        let plain_close = serde_json::json!({
            "duration": 200.0, "plainLyrics": "plain"
        });
        let synced_far = serde_json::json!({
            "duration": 400.0, "syncedLyrics": "[00:01]far"
        });
        let synced_close = serde_json::json!({
            "duration": 203.0, "syncedLyrics": "[00:01]close"
        });
        let hits = vec![plain_close, synced_far, synced_close];
        let got = pick_hit(&hits, 200.0, "k").unwrap();
        assert_eq!(got.synced[0].text, "close");
        // Unknown track duration: first synced hit wins.
        let got = pick_hit(&hits, 0.0, "k").unwrap();
        assert_eq!(got.synced[0].text, "far");
        assert!(pick_hit(&[], 200.0, "k").is_none());
    }

    #[test]
    fn track_key_and_url_encode() {
        assert_eq!(track_key("  Song ", " ARTIST"), "song|artist");
        assert_eq!(url_encode("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(url_encode("~ok-_.x9"), "~ok-_.x9");
        // Non-ASCII is percent-encoded per UTF-8 byte.
        assert_eq!(url_encode("é"), "%C3%A9");
    }

    #[test]
    fn cleans_video_titles() {
        assert_eq!(
            clean_terms(
                "Ariana Grande - 7 rings (Official Video)",
                "ArianaGrandeVevo"
            ),
            ("7 rings".into(), "Ariana Grande".into())
        );
        assert_eq!(
            clean_terms("Yesterday", "The Beatles"),
            ("Yesterday".into(), "The Beatles".into())
        );
        // Non-noise brackets survive; " - Topic" channels unwrap.
        assert_eq!(
            clean_terms("Song (feat. Someone) [Remastered]", "Artist - Topic"),
            ("Song (feat. Someone)".into(), "Artist".into())
        );
        // Unclosed bracket and pipe suffix do not panic or hang.
        assert_eq!(
            clean_terms("Song (Official Video", "Artist"),
            ("Song (Official Video".into(), "Artist".into())
        );
        assert_eq!(
            clean_terms("Artist - Song | Official Audio", "chan"),
            ("Song".into(), "Artist".into())
        );
        // Absurd metadata lengths are capped before scanning.
        let (t, a) = clean_terms(&"x".repeat(100_000), &"y".repeat(100_000));
        assert!(t.chars().count() <= MAX_TERM_CHARS);
        assert!(a.chars().count() <= MAX_TERM_CHARS);
    }
}
