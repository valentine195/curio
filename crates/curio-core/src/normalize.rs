use crate::types::{CanonicalMaker, LicenseType};
use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;
use url::Url;

static WS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static CENTURY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,2})(?:st|nd|rd|th)\s+century(?:\s*(b\.?c\.?e?\.?|a\.?d\.?|c\.?e\.?))?\b")
        .unwrap()
});
static YEAR_RANGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,4})\s*(?:–|—|-|to|/)\s*(\d{1,4})\s*(b\.?c\.?e?\.?|c\.?e\.?|a\.?d\.?)?\b")
        .unwrap()
});
static DECADE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{3,4})s\s*(b\.?c\.?e?\.?)?\b").unwrap()
});
static SINGLE_YEAR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,4})\s*(b\.?c\.?e?\.?|c\.?e\.?|a\.?d\.?)?\b").unwrap()
});
static BAD_DIM_FRAGMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[\s,;:])(?:x\s+)+(?:in\.?|cm\.?|mm\.?|ft\.?|m\.?|lb\.?|lbs\.?|kg\.?|g\.?|oz\.?)\b")
        .unwrap()
});
static TRAILING_X_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*x\s*(?:in\.?|cm\.?|mm\.?|ft\.?|m\.?)?\s*$").unwrap()
});
static SCRIPT_STYLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(script|style)\b[^>]*>.*?</(script|style)>").unwrap()
});
static HTML_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<\s*(/)?\s*([a-z0-9]+)(?:\s[^>]*)?(/)?\s*>").unwrap()
});

/// Sanitizes museum rich-text descriptions to a strict formatting-only allowlist
/// (`p`, `br`, `em`, `i`, `strong`, `b`, `sup`, `sub`, `blockquote`, `ul`, `ol`, `li`),
/// stripping all attributes, `<script>`/`<style>` blocks, and disallowed tags.
pub fn sanitize_rich_text(raw: &str) -> Option<String> {
    let without_scripts = SCRIPT_STYLE_RE.replace_all(raw, "");
    let cleaned = HTML_TAG_RE.replace_all(&without_scripts, |caps: &regex::Captures| {
        let is_closing = caps.get(1).is_some();
        let tag = caps[2].to_ascii_lowercase();
        match tag.as_str() {
            "br" => "<br>".to_string(),
            "p" | "em" | "i" | "strong" | "b" | "sup" | "sub" | "blockquote" | "ul" | "ol"
            | "li" => {
                if is_closing {
                    format!("</{tag}>")
                } else {
                    format!("<{tag}>")
                }
            }
            _ => String::new(),
        }
    });
    let collapsed = collapse_ws(&cleaned);
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed)
    }
}

/// Collapses consecutive whitespace and trims leading/trailing whitespace.
pub fn collapse_ws(s: &str) -> String {
    WS_RE.replace_all(s.trim(), " ").into_owned()
}

/// Ensures title is never empty. Returns `(normalized_title, is_fallback)`.
pub fn normalize_title(
    raw_title: Option<&str>,
    object_type: Option<&str>,
    descriptors: &[&str],
) -> (String, bool) {
    if let Some(t) = raw_title.map(collapse_ws).filter(|s| !is_blank_or_placeholder(s)) {
        return (t, false);
    }
    if let Some(ot) = object_type.map(collapse_ws).filter(|s| !is_blank_or_placeholder(s)) {
        return (ot, true);
    }
    for desc in descriptors {
        let cleaned = collapse_ws(desc);
        if !is_blank_or_placeholder(&cleaned) {
            return (cleaned, true);
        }
    }
    ("Untitled Object".to_string(), true)
}

fn is_blank_or_placeholder(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower == "untitled"
        || lower == "null"
        || lower == "undefined"
        || lower == "n/a"
        || lower == "none"
}

/// Preserves `display_date` (trimmed) and extracts signed `(year_start, year_end)`.
/// Negative years represent BCE.
pub fn parse_date_range(
    raw_display_date: Option<&str>,
    explicit_start: Option<i32>,
    explicit_end: Option<i32>,
) -> (Option<String>, Option<i32>, Option<i32>) {
    let display = raw_display_date
        .map(collapse_ws)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("unknown") && !s.eq_ignore_ascii_case("n/a"));

    let (mut start, mut end) = (explicit_start, explicit_end);

    if start.is_none()
        && let Some(ref d) = display
    {
        let (parsed_start, parsed_end) = extract_years_from_text(d);
        start = parsed_start;
        if end.is_none() {
            end = parsed_end;
        }
    }

    if let (Some(s), Some(e)) = (start, end)
        && s > e
    {
        // Guard against inverted ranges
        start = Some(e);
        end = Some(s);
    }

    if end.is_none() {
        end = start;
    }

    (display, start, end)
}

fn is_bce_marker(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("bc")
}

fn extract_years_from_text(text: &str) -> (Option<i32>, Option<i32>) {
    let global_bce = text.to_ascii_lowercase().contains("bce")
        || text.to_ascii_lowercase().contains("b.c");

    // 1. Century expressions: e.g. "4th century BCE", "19th century"
    if let Some(caps) = CENTURY_RE.captures(text)
        && let Ok(c) = caps[1].parse::<i32>()
        && (1..=40).contains(&c)
    {
        let bce = caps.get(2).is_some_and(|m| is_bce_marker(m.as_str())) || global_bce;
        if bce {
            return (Some(-c * 100), Some(-(c - 1) * 100 - 1));
        } else {
            return (Some((c - 1) * 100), Some(c * 100 - 1));
        }
    }

    // 2. Explicit ranges: "1903-1905", "400–350 BCE", "1890-95"
    if let Some(caps) = YEAR_RANGE_RE.captures(text)
        && let (Ok(mut y1), Ok(mut y2)) = (caps[1].parse::<i32>(), caps[2].parse::<i32>())
    {
        let bce = caps.get(3).is_some_and(|m| is_bce_marker(m.as_str())) || global_bce;
        // Handle short suffix like "1890-95" -> 1895
        if !bce && y1 >= 1000 && y2 < 100 {
            y2 = (y1 / 100) * 100 + y2;
        }
        if bce {
            y1 = -y1;
            y2 = -y2;
        }
        let (lo, hi) = if y1 <= y2 { (y1, y2) } else { (y2, y1) };
        return (Some(lo), Some(hi));
    }

    // 3. Decades: "1920s", "450s BCE"
    if let Some(caps) = DECADE_RE.captures(text)
        && let Ok(y) = caps[1].parse::<i32>()
    {
        let bce = caps.get(2).is_some_and(|m| is_bce_marker(m.as_str())) || global_bce;
        if bce {
            return (Some(-y - 9), Some(-y));
        } else {
            return (Some(y), Some(y + 9));
        }
    }

    // 4. Single year: "ca. 1650", "400 BCE", "1903"
    for caps in SINGLE_YEAR_RE.captures_iter(text) {
        if let Ok(y) = caps[1].parse::<i32>() {
            let bce = caps.get(2).is_some_and(|m| is_bce_marker(m.as_str())) || global_bce;
            if bce && (1..=10000).contains(&y) {
                return (Some(-y), Some(-y));
            }
            if !bce && (100..=2100).contains(&y) {
                return (Some(y), Some(y));
            }
        }
    }

    (None, None)
}

/// Cleans dimension strings by removing malformed dangling units like `x in` with missing numbers.
pub fn clean_dimensions(raw: &str) -> Option<String> {
    let mut s = collapse_ws(raw);
    if s.is_empty() {
        return None;
    }

    // Must contain at least one digit to be a meaningful dimension
    if !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }

    // Remove malformed standalone `x in` / `x cm` segments
    while BAD_DIM_FRAGMENT_RE.is_match(&s) {
        let next = BAD_DIM_FRAGMENT_RE.replace_all(&s, " ").into_owned();
        if next == s {
            break;
        }
        s = collapse_ws(&next);
    }

    s = TRAILING_X_RE.replace(&s, "").into_owned();
    s = collapse_ws(&s)
        .trim_matches(|c: char| c == ',' || c == ';' || c == ':' || c == '-')
        .trim()
        .to_string();

    if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) {
        None
    } else {
        Some(s)
    }
}

/// Deterministically maps upstream license / rights text to `LicenseType`.
pub fn map_license(raw: Option<&str>, is_public_domain_hint: Option<bool>) -> LicenseType {
    if let Some(text) = raw {
        let lower = text.to_ascii_lowercase();
        if lower.contains("cc0") || lower.contains("cc-0") || lower.contains("zero/1.0") {
            return LicenseType::Cc0;
        }
        if lower.contains("public domain") || lower.contains("no copyright") || lower.contains("pdm") {
            return LicenseType::PublicDomain;
        }
        if lower.contains("cc-by-nc") || lower.contains("cc by-nc") || lower.contains("by-nc") {
            return LicenseType::CcByNc;
        }
        if lower.contains("cc-by-sa") || lower.contains("cc by-sa") || lower.contains("by-sa") {
            return LicenseType::CcBySa;
        }
        if lower.contains("cc-by") || lower.contains("cc by") || lower.contains("creativecommons.org/licenses/by/") {
            return LicenseType::CcBy;
        }
        if lower.contains("in copyright")
            || lower.contains("all rights reserved")
            || lower.contains("restricted")
            || lower.contains("copyrighted")
            || lower.contains("©")
        {
            return LicenseType::Restricted;
        }
    }

    match is_public_domain_hint {
        Some(true) => LicenseType::PublicDomain,
        Some(false) => LicenseType::Restricted,
        None => LicenseType::Unknown,
    }
}

/// Validates and normalizes an upstream media URL; rejects null, empty, `undefined`, or malformed URLs.
pub fn sanitize_media_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("undefined") || lower == "null" {
        return None;
    }
    let normalized = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_string()
    };
    let parsed = Url::parse(&normalized).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    if parsed.host_str().is_none() {
        return None;
    }
    Some(parsed.to_string())
}

/// Returns clean alt text, never `"undefined"` or `"undefined-thumbnail"`.
pub fn sanitize_alt_text(raw: Option<&str>, fallback_title: &str) -> Option<String> {
    if let Some(s) = raw.map(collapse_ws) {
        let lower = s.to_ascii_lowercase();
        if !s.is_empty() && !lower.contains("undefined") && lower != "null" {
            return Some(s);
        }
    }
    let fb = collapse_ws(fallback_title);
    if !fb.is_empty() && fb != "Untitled Object" {
        Some(fb)
    } else {
        None
    }
}

/// Groups repeated upstream key/value pairs into deduplicated JSON arrays under normalized keys.
pub fn group_attributes<I>(pairs: I) -> Value
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen_per_key: BTreeMap<String, HashSet<String>> = BTreeMap::new();

    for (raw_k, raw_v) in pairs {
        let key = normalize_attr_key(&raw_k);
        let val = collapse_ws(&raw_v);
        if key.is_empty() || val.is_empty() {
            continue;
        }
        let dedup_key = val.to_ascii_lowercase();
        let seen = seen_per_key.entry(key.clone()).or_default();
        if seen.insert(dedup_key) {
            grouped.entry(key).or_default().push(val);
        }
    }

    let mut map = Map::new();
    for (k, vals) in grouped {
        map.insert(k, Value::Array(vals.into_iter().map(Value::String).collect()));
    }
    Value::Object(map)
}

fn normalize_attr_key(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    out.trim_end_matches('_').to_string()
}

/// Computes the deterministic 0–100 quality score based on visual and metadata completeness.
/// 3D model availability is intentionally excluded so 3D scans do not crowd out 2D works.
pub fn compute_quality_score(
    has_primary_image: bool,
    is_fallback_title: bool,
    summary: Option<&str>,
    year_start: Option<i32>,
    has_maker: bool,
) -> i16 {
    let mut score: i16 = 0;
    if has_primary_image {
        score += 45;
    }
    if !is_fallback_title {
        score += 15;
    }
    if summary.is_some_and(|s| s.trim().len() > 40) {
        score += 15;
    }
    if year_start.is_some() {
        score += 15;
    }
    if has_maker {
        score += 10;
    }
    score
}

/// Computes a deterministic SHA-256 hash of a canonicalized JSON payload (sorted keys recursively).
pub fn canonical_json_sha256(value: &Value) -> [u8; 32] {
    let canonical = canonicalize_value(value);
    let bytes = serde_json::to_vec(&canonical).expect("serializing serde_json::Value cannot fail");
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    hasher.finalize().into()
}

fn canonicalize_value(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut sorted: BTreeMap<String, Value> = BTreeMap::new();
            for (k, val) in map {
                sorted.insert(k.clone(), canonicalize_value(val));
            }
            let mut out = Map::new();
            for (k, val) in sorted {
                out.insert(k, val);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_value).collect()),
        other => other.clone(),
    }
}

/// Builds a clean, human-readable attribution string for the object detail view.
pub fn format_attribution(
    title: &str,
    makers: &[CanonicalMaker],
    display_date: Option<&str>,
    museum_name: &str,
    license: LicenseType,
    source_url: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = makers.first() {
        let maker_str = match &m.qualifier {
            Some(q) if !q.is_empty() => format!("{q} {}", m.name),
            _ => m.name.clone(),
        };
        parts.push(maker_str);
    }
    parts.push(format!("\"{title}\""));
    if let Some(d) = display_date.filter(|d| !d.is_empty()) {
        parts.push(d.to_string());
    }
    parts.push(museum_name.to_string());
    parts.push(license.display_label().to_string());
    if !source_url.is_empty() {
        parts.push(source_url.to_string());
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_normalize_title_fallbacks() {
        assert_eq!(
            normalize_title(Some("  Apollo 11  "), Some("spacecraft"), &[]),
            ("Apollo 11".to_string(), false)
        );
        assert_eq!(
            normalize_title(Some("   "), Some("Aircraft"), &[]),
            ("Aircraft".to_string(), true)
        );
        assert_eq!(
            normalize_title(None, None, &["", "Bronze Vessel"]),
            ("Bronze Vessel".to_string(), true)
        );
        assert_eq!(
            normalize_title(None, None, &[]),
            ("Untitled Object".to_string(), true)
        );
    }

    #[test]
    fn test_parse_date_range_bce_and_ce() {
        assert_eq!(
            parse_date_range(Some("400 BCE"), None, None),
            (Some("400 BCE".into()), Some(-400), Some(-400))
        );
        assert_eq!(
            parse_date_range(Some("4th century BCE"), None, None),
            (Some("4th century BCE".into()), Some(-400), Some(-301))
        );
        assert_eq!(
            parse_date_range(Some("ca. 1650"), None, None),
            (Some("ca. 1650".into()), Some(1650), Some(1650))
        );
        assert_eq!(
            parse_date_range(Some("1903-1905"), None, None),
            (Some("1903-1905".into()), Some(1903), Some(1905))
        );
        assert_eq!(
            parse_date_range(Some("1920s"), None, None),
            (Some("1920s".into()), Some(1920), Some(1929))
        );
        assert_eq!(
            parse_date_range(Some("1890-95"), None, None),
            (Some("1890-95".into()), Some(1890), Some(1895))
        );
    }

    #[test]
    fn test_clean_dimensions() {
        assert_eq!(clean_dimensions("x in"), None);
        assert_eq!(clean_dimensions("12 x 8 in."), Some("12 x 8 in.".into()));
        assert_eq!(
            clean_dimensions("12 x 8 x in"),
            Some("12 x 8".into())
        );
        assert_eq!(clean_dimensions("   "), None);
    }

    #[test]
    fn test_map_license() {
        assert_eq!(map_license(Some("CC0 1.0"), None), LicenseType::Cc0);
        assert_eq!(map_license(Some("Public Domain"), None), LicenseType::PublicDomain);
        assert_eq!(map_license(Some("CC BY-NC 4.0"), None), LicenseType::CcByNc);
        assert_eq!(map_license(Some("CC BY-SA 4.0"), None), LicenseType::CcBySa);
        assert_eq!(map_license(Some("CC BY 4.0"), None), LicenseType::CcBy);
        assert_eq!(map_license(Some("In Copyright"), None), LicenseType::Restricted);
        assert_eq!(map_license(None, Some(true)), LicenseType::PublicDomain);
        assert_eq!(map_license(None, None), LicenseType::Unknown);
    }

    #[test]
    fn test_sanitize_media_url_and_alt() {
        assert_eq!(sanitize_media_url("undefined-thumbnail"), None);
        assert_eq!(sanitize_media_url("https://ids.si.edu/undefined"), None);
        assert_eq!(
            sanitize_media_url("https://ids.si.edu/ids/deliveryService?id=NASM-123"),
            Some("https://ids.si.edu/ids/deliveryService?id=NASM-123".into())
        );
        assert_eq!(
            sanitize_alt_text(Some("undefined-thumbnail"), "Wright Flyer"),
            Some("Wright Flyer".into())
        );
    }

    #[test]
    fn test_group_attributes_deduplicates() {
        let grouped = group_attributes(vec![
            ("Physical Description".into(), "Wood".into()),
            ("Physical Description".into(), "wood".into()),
            ("Physical Description".into(), "Metal".into()),
        ]);
        assert_eq!(
            grouped,
            json!({ "physical_description": ["Wood", "Metal"] })
        );
    }

    #[test]
    fn test_quality_score() {
        assert_eq!(
            compute_quality_score(
                true,
                false,
                Some("A detailed summary that is definitely longer than forty characters."),
                Some(1969),
                true
            ),
            100
        );
        assert_eq!(compute_quality_score(false, true, None, None, false), 0);
    }

    #[test]
    fn test_canonical_json_sha256_order_independent() {
        let a = json!({"b": 1, "a": {"y": 2, "x": 3}});
        let b = json!({"a": {"x": 3, "y": 2}, "b": 1});
        assert_eq!(canonical_json_sha256(&a), canonical_json_sha256(&b));
    }

    #[test]
    fn test_sanitize_rich_text() {
        assert_eq!(
            sanitize_rich_text(
                "<p class=\"lead\" onclick=\"alert(1)\">The <em>Peony</em> shade<script>evil()</script> &amp; <a href=\"javascript:x\">link</a><br/>line 2</p>"
            ),
            Some("<p>The <em>Peony</em> shade &amp; link<br>line 2</p>".into())
        );
        assert_eq!(sanitize_rich_text("   <script>x</script>  "), None);
    }
}
