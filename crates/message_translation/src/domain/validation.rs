use super::TranslationPiece;

/// Normalize layout whitespace, without changing any words or punctuation.
pub fn normalized_text(text: &str) -> String {
    text.split(|value: char| value.is_whitespace() || value == '\u{feff}')
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn slots(text: &str, count: usize) -> Option<Vec<&str>> {
    if count < 2 || !text.starts_with("⟦0⟧") || !text.ends_with(&format!("⟦{}⟧", count - 1))
    {
        return None;
    }
    let mut slots = Vec::with_capacity(count + 1);
    let mut remaining = text;
    while let Some((before, after)) = remaining.split_once('⟦') {
        if before.contains('⟧') {
            return None;
        }
        let (index, after) = after.split_once('⟧')?;
        if index != slots.len().to_string() {
            return None;
        }
        slots.push(before);
        remaining = after;
    }
    if slots.len() != count || remaining.contains('⟧') {
        return None;
    }
    slots.push(remaining);
    Some(slots)
}

/// Reconstruct source literally; protected originals are never parsed or recursively substituted.
pub fn restored_piece(piece: &TranslationPiece) -> Option<String> {
    let parts = slots(&piece.text, piece.placeholders.len())?;
    if !piece.placeholders.first()?.is_empty() || !piece.placeholders.last()?.is_empty() {
        return None;
    }
    if !parts
        .iter()
        .any(|part| part.chars().any(char::is_alphabetic))
    {
        return None;
    }
    let mut restored = String::new();
    for (part, value) in parts.iter().zip(&piece.placeholders) {
        restored.push_str(part);
        restored.push_str(value);
    }
    restored.push_str(parts.last()?);
    Some(restored)
}

/// Preserve every token and formatting slot; reject missing prose and invented token syntax.
pub fn valid_result(piece: &TranslationPiece, text: &str) -> bool {
    let Some(original) = slots(&piece.text, piece.placeholders.len()) else {
        return false;
    };
    let Some(translated) = slots(text, piece.placeholders.len()) else {
        return false;
    };
    if original
        .iter()
        .zip(&translated)
        .any(|(before, after)| before.trim().is_empty() && !after.trim().is_empty())
    {
        return false;
    }
    translated
        .iter()
        .any(|part| part.chars().any(char::is_alphabetic))
}
