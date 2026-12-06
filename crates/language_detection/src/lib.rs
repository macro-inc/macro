//! Conservative language identification for canonical stored message text.
use std::sync::OnceLock;

use lingua::{LanguageDetector, LanguageDetectorBuilder};

/// ISO 639-1 language of prose, or unknown if too short or ambiguous.
#[tracing::instrument(name = "message.detect_language", skip_all, fields(sample_characters = tracing::field::Empty, language = tracing::field::Empty))]
pub fn detect(text: &str) -> Option<String> {
    // Bound both scoring and the letter count for provider-sized message bodies.
    let end = text
        .char_indices()
        .nth(4096)
        .map_or(text.len(), |(index, _)| index);
    let text = &text[..end];
    tracing::Span::current().record("sample_characters", text.chars().count() as i64);
    let letter_count = text.chars().filter(|c| c.is_alphabetic()).count();
    if letter_count < 10 {
        return None;
    }

    static DETECTOR: OnceLock<LanguageDetector> = OnceLock::new();
    let detector = DETECTOR.get_or_init(|| LanguageDetectorBuilder::from_all_languages().build());
    let confidence = detector.compute_language_confidence_values(text);
    let first = confidence.first()?;
    let second = confidence.get(1)?;
    let (minimum, margin) = if letter_count < 20 {
        (0.95, 0.30)
    } else {
        (0.60, 0.20)
    };
    if first.1 < minimum || first.1 - second.1 < margin {
        return None;
    }

    let language = first.0.iso_code_639_1().to_string().to_lowercase();
    tracing::Span::current().record("language", language.as_str());
    Some(language)
}

/// Whether a two-letter code identifies a language supported by the detector.
pub fn supported_code(code: &str) -> bool {
    lingua::Language::all().into_iter().any(|language| {
        language
            .iso_code_639_1()
            .to_string()
            .eq_ignore_ascii_case(code)
    })
}
