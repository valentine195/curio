use sha2::{Digest, Sha256};

pub const EMBEDDING_DIM: usize = 256;

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "that", "this", "was", "were", "are", "his", "her",
    "its", "their", "into", "onto", "over", "under", "about", "above", "below", "between",
    "through", "during", "before", "after", "made", "used", "such", "also", "more", "most",
    "some", "than", "then", "them", "they", "have", "has", "had", "been", "being", "which",
    "while", "where", "when", "who", "whom", "whose", "will", "would", "could", "should",
    "other", "each", "many", "very", "only", "part", "form", "side", "both", "one", "two",
    "three", "first", "second", "object", "work", "piece", "item", "museum", "collection",
    "untitled", "unknown", "circa",
];

#[derive(Debug, Default)]
pub struct EmbeddingInput<'a> {
    pub title: &'a str,
    pub object_type: Option<&'a str>,
    pub medium: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub year_start: Option<i32>,
    pub year_end: Option<i32>,
    pub makers: &'a [String],
    pub tags: &'a [String],
}

/// Formats a museum object's structured metadata into a concise natural-language
/// passage suitable for dense semantic embedding models (e.g. BGE-small-en-v1.5).
pub fn format_embedding_text(input: &EmbeddingInput<'_>) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(8);

    let title = input.title.trim();
    if !title.is_empty() {
        parts.push(title.to_string());
    }

    if let Some(ot) = input.object_type.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("Type: {ot}"));
    }

    if let Some(med) = input.medium.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("Medium: {med}"));
    }

    if !input.makers.is_empty() {
        let joined = input
            .makers
            .iter()
            .map(|m| m.trim())
            .filter(|m| !m.is_empty())
            .take(5)
            .collect::<Vec<_>>()
            .join(", ");
        if !joined.is_empty() {
            parts.push(format!("Makers: {joined}"));
        }
    }

    if let Some(y) = input.year_start.or(input.year_end) {
        let era = if y < 0 {
            format!("{} BCE", y.unsigned_abs())
        } else {
            format!("{y} CE")
        };
        parts.push(format!("Date: {era}"));
    }

    if !input.tags.is_empty() {
        let joined = input
            .tags
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .take(12)
            .collect::<Vec<_>>()
            .join(", ");
        if !joined.is_empty() {
            parts.push(format!("Subjects: {joined}"));
        }
    }

    if let Some(summary) = input.summary {
        let plain = strip_tags_fast(summary);
        let collapsed: String = plain.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() {
            let truncated: String = collapsed.chars().take(600).collect();
            parts.push(truncated);
        }
    }

    parts.join(". ")
}

/// Computes a deterministic 256-dim L2-normalized semantic feature vector across
/// title, object type, medium, tags, makers, summary terms, and historical era buckets.
pub fn compute_object_embedding(input: &EmbeddingInput<'_>) -> Vec<f32> {
    let mut vec = vec![0.0f32; EMBEDDING_DIM];

    // 1. Title tokens + bigrams (weight 2.2)
    add_text_features(&mut vec, input.title, 2.2, true);

    // 2. Object type (weight 2.6)
    if let Some(ot) = input.object_type {
        add_text_features(&mut vec, ot, 2.6, false);
        add_hashed_feature(&mut vec, &format!("type:{}", ot.trim().to_ascii_lowercase()), 2.0);
    }

    // 3. Medium / materials (weight 2.0)
    if let Some(med) = input.medium {
        add_text_features(&mut vec, med, 2.0, false);
    }

    // 4. Tags (weight 2.2)
    for tag in input.tags {
        add_text_features(&mut vec, tag, 2.2, false);
    }

    // 5. Makers (weight 1.2)
    for maker in input.makers {
        add_text_features(&mut vec, maker, 1.2, false);
    }

    // 6. Summary prose (weight 1.1, strip any inline HTML tags first)
    if let Some(summary) = input.summary {
        let plain = strip_tags_fast(summary);
        add_text_features(&mut vec, &plain, 1.1, false);
    }

    // 7. Historical era buckets (weight 2.0) — bridges BCE/CE artifacts across museums
    if let Some(y) = input.year_start.or(input.year_end) {
        for bucket in era_buckets(y) {
            add_hashed_feature(&mut vec, bucket, 2.0);
        }
    }

    // L2 normalize to unit vector for exact cosine similarity in pgvector
    let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

/// Formats a vector slice as a pgvector text literal: `[0.123456,-0.234567,...]`.
pub fn format_pgvector(v: &[f32]) -> String {
    let mut out = String::with_capacity(v.len() * 10 + 2);
    out.push('[');
    for (i, val) in v.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        use std::fmt::Write;
        let _ = write!(out, "{val:.6}");
    }
    out.push(']');
    out
}

fn strip_tags_fast(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn tokenize(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_ascii_lowercase())
        .filter(|w| w.len() >= 3 && !w.chars().all(|c| c.is_ascii_digit()))
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .map(light_stem)
        .collect()
}

fn light_stem(word: String) -> String {
    if word.len() > 5 {
        if let Some(s) = word.strip_suffix("ies") {
            return format!("{s}y");
        }
        if let Some(s) = word.strip_suffix("ing") {
            return s.to_string();
        }
        if let Some(s) = word.strip_suffix("es") {
            return s.to_string();
        }
        if let Some(s) = word.strip_suffix('s') {
            return s.to_string();
        }
    }
    word
}

fn add_text_features(vec: &mut [f32], text: &str, weight: f32, include_bigrams: bool) {
    let tokens = tokenize(text);
    for tok in &tokens {
        add_hashed_feature(vec, tok, weight);
    }
    if include_bigrams && tokens.len() >= 2 {
        for pair in tokens.windows(2) {
            add_hashed_feature(vec, &format!("{}_{}", pair[0], pair[1]), weight * 0.7);
        }
    }
}

fn add_hashed_feature(vec: &mut [f32], feature: &str, weight: f32) {
    let digest = Sha256::digest(feature.as_bytes());
    // Project each feature into 2 orthogonal signed buckets to reduce hash collisions
    let idx1 = u16::from_le_bytes([digest[0], digest[1]]) as usize % EMBEDDING_DIM;
    let sign1 = if digest[2] & 1 == 0 { 1.0 } else { -1.0 };
    vec[idx1] += sign1 * weight;

    let idx2 = u16::from_le_bytes([digest[3], digest[4]]) as usize % EMBEDDING_DIM;
    let sign2 = if digest[5] & 1 == 0 { 1.0 } else { -1.0 };
    vec[idx2] += sign2 * weight * 0.5;
}

fn era_buckets(year: i32) -> Vec<&'static str> {
    let mut b = Vec::new();
    if year < -1000 {
        b.push("era:ancient_early_bce");
        b.push("era:antiquity");
    } else if year < 0 {
        b.push("era:ancient_bce");
        b.push("era:antiquity");
    } else if year < 500 {
        b.push("era:classical_ce");
        b.push("era:antiquity");
    } else if year < 1450 {
        b.push("era:medieval");
    } else if year < 1750 {
        b.push("era:early_modern");
    } else if year < 1900 {
        b.push("era:industrial_19c");
    } else if year < 1960 {
        b.push("era:modern_early_20c");
    } else {
        b.push("era:contemporary");
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cosine(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
    }

    #[test]
    fn test_cross_museum_semantic_similarity() {
        let aic_coffin = compute_object_embedding(&EmbeddingInput {
            title: "Coffin and Mummy of Paankhaenamun",
            object_type: Some("funerary object"),
            medium: Some("Cartonnage, gold leaf, pigment"),
            summary: Some("Ancient Egyptian funerary coffin from Thebes with painted deities."),
            year_start: Some(-924),
            year_end: Some(-889),
            makers: &["Ancient Egyptian".into()],
            tags: &["ancient art".into(), "coffin".into()],
        });

        let smg_amulet = compute_object_embedding(&EmbeddingInput {
            title: "Gold amulet in the form of a cobra",
            object_type: Some("amulet"),
            medium: Some("Gold"),
            summary: Some("Ancient Egyptian gold funerary amulet from the New Kingdom."),
            year_start: Some(-1200),
            year_end: Some(-100),
            makers: &[],
            tags: &["ancient art".into()],
        });

        let nasm_apollo = compute_object_embedding(&EmbeddingInput {
            title: "Command Module, Apollo 11",
            object_type: Some("spacecraft"),
            medium: Some("Aluminum, titanium, steel"),
            summary: Some("Spacecraft that carried astronauts to the Moon and back."),
            year_start: Some(1969),
            year_end: Some(1969),
            makers: &["North American Rockwell".into()],
            tags: &["spaceflight".into()],
        });

        let sim_ancient = cosine(&aic_coffin, &smg_amulet);
        let sim_unrelated = cosine(&aic_coffin, &nasm_apollo);
        assert!(
            sim_ancient > sim_unrelated + 0.25,
            "expected ancient Egyptian works ({sim_ancient:.3}) to be far closer than Apollo 11 ({sim_unrelated:.3})"
        );
    }
}
