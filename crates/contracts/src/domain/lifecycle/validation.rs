//! Limits on what callers may put in a packet. The web app keeps within
//! them; the server checks because it cannot trust who calls it.

use std::collections::HashSet;

use email_validator::is_valid_email;

use crate::domain::models::{
    AdoptedSignature, DraftInput, FieldBox, FieldValue, MAX_MARK_LENGTH, PacketError, PacketField,
    SigningInput,
};

#[cfg(test)]
mod test;

/// Longest title, recipient name, or company, in characters.
const MAX_NAME_CHARS: usize = 200;
/// Longest email address, in characters.
const MAX_EMAIL_CHARS: usize = 320;
/// Most documents a packet holds.
const MAX_DOCUMENTS: usize = 20;
/// Most recipients a packet goes to.
const MAX_RECIPIENTS: usize = 50;
/// Most databases a packet lives in.
const MAX_DATABASES: usize = 20;
/// Longest signing window, in days.
const MAX_EXPIRATION_DAYS: u16 = 365;
/// Longest wait between reminders, in days.
const MAX_REMINDER_DAYS: u16 = 90;
/// Most fields placed on a packet.
const MAX_FIELDS: usize = 2000;
/// Longest text a signer enters in a field, in characters.
const MAX_TEXT_VALUE_CHARS: usize = 2000;
/// Longest typed signature or initials, in characters.
const MAX_TYPED_MARK_CHARS: usize = 200;
/// Longest reason for declining or voiding, in characters.
const MAX_REASON_CHARS: usize = 1000;
/// How far past the page edge a box may reach, to absorb rounding in the
/// arithmetic that placed it.
const PAGE_EDGE_TOLERANCE: f64 = 1e-6;
/// What a drawn or uploaded mark starts with: an image held as a data URL.
const IMAGE_DATA_URL_PREFIX: &str = "data:image/";

/// Whether `text` has more than `limit` characters.
fn is_longer_than(text: &str, limit: usize) -> bool {
    text.chars().count() > limit
}

/// Refuse a draft that breaks a limit.
pub(super) fn check_draft(input: &DraftInput) -> Result<(), PacketError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(PacketError::Invalid("the title is empty"));
    }
    if is_longer_than(title, MAX_NAME_CHARS) {
        return Err(PacketError::Invalid("the title is too long"));
    }

    if input.documents.is_empty() {
        return Err(PacketError::Invalid("the packet has no documents"));
    }
    if input.documents.len() > MAX_DOCUMENTS {
        return Err(PacketError::Invalid("the packet has too many documents"));
    }

    if input.recipients.len() > MAX_RECIPIENTS {
        return Err(PacketError::Invalid("the packet has too many recipients"));
    }
    let mut recipient_ids = HashSet::new();
    for recipient in &input.recipients {
        let name = recipient.name.trim();
        if name.is_empty() {
            return Err(PacketError::Invalid("a recipient's name is empty"));
        }
        if is_longer_than(name, MAX_NAME_CHARS) {
            return Err(PacketError::Invalid("a recipient's name is too long"));
        }
        if is_longer_than(&recipient.email, MAX_EMAIL_CHARS) {
            return Err(PacketError::Invalid("a recipient's email is too long"));
        }
        if !is_valid_email(&recipient.email) {
            return Err(PacketError::Invalid("a recipient's email is not valid"));
        }
        if !recipient_ids.insert(recipient.id) {
            return Err(PacketError::Invalid("two recipients share an id"));
        }
    }

    let company_is_too_long = input
        .company
        .as_deref()
        .is_some_and(|company| is_longer_than(company, MAX_NAME_CHARS));
    if company_is_too_long {
        return Err(PacketError::Invalid("the company is too long"));
    }

    if !(1..=MAX_EXPIRATION_DAYS).contains(&input.expiration_days) {
        return Err(PacketError::Invalid(
            "the signing window is too short or too long",
        ));
    }
    let reminders_are_out_of_range = input
        .reminder_days
        .is_some_and(|days| !(1..=MAX_REMINDER_DAYS).contains(&days));
    if reminders_are_out_of_range {
        return Err(PacketError::Invalid(
            "reminders are too close together or too far apart",
        ));
    }

    if input.database_ids.len() > MAX_DATABASES {
        return Err(PacketError::Invalid("the packet is in too many databases"));
    }
    Ok(())
}

/// Refuse more fields than a packet holds. Checked on its own, before
/// anything walks the fields.
pub(super) fn check_field_count(fields: &[PacketField]) -> Result<(), PacketError> {
    if fields.len() > MAX_FIELDS {
        return Err(PacketError::Invalid("the packet has too many fields"));
    }
    Ok(())
}

/// Refuse fields that share an id or whose box is not on its page.
pub(super) fn check_fields(fields: &[PacketField]) -> Result<(), PacketError> {
    let mut field_ids = HashSet::new();
    for field in fields {
        if !field_ids.insert(field.id) {
            return Err(PacketError::Invalid("two fields share an id"));
        }
        if !is_on_page(&field.area) {
            return Err(PacketError::Invalid("a field's box is not on its page"));
        }
    }
    Ok(())
}

/// Whether a box has a real size and lies within its page.
fn is_on_page(area: &FieldBox) -> bool {
    let numbers = [area.x_pct, area.y_pct, area.width_pct, area.height_pct];
    if numbers.iter().any(|number| !number.is_finite()) {
        return false;
    }

    let starts_on_page = area.x_pct >= 0.0 && area.y_pct >= 0.0;
    let has_size = area.width_pct > 0.0 && area.height_pct > 0.0;
    let page_edge = 1.0 + PAGE_EDGE_TOLERANCE;
    let ends_on_page =
        area.x_pct + area.width_pct <= page_edge && area.y_pct + area.height_pct <= page_edge;

    starts_on_page && has_size && ends_on_page
}

/// Refuse a signature that is blank, too large, or not what it claims to
/// be, and entered text that is too long.
pub(super) fn check_signing(input: &SigningInput) -> Result<(), PacketError> {
    let marks = [&input.signature, &input.initials];

    if marks.iter().any(|mark| is_blank(mark)) {
        return Err(PacketError::SignatureMissing);
    }
    if marks.iter().any(|mark| is_too_large(mark)) {
        return Err(PacketError::SignatureTooLarge);
    }
    for mark in marks {
        check_mark(mark)?;
    }

    let a_value_is_too_long = input.values.values().any(|value| match value {
        FieldValue::Text(text) => is_longer_than(text, MAX_TEXT_VALUE_CHARS),
        FieldValue::Checked(_) => false,
    });
    if a_value_is_too_long {
        return Err(PacketError::Invalid("a field's text is too long"));
    }
    Ok(())
}

fn is_blank(mark: &AdoptedSignature) -> bool {
    match mark {
        AdoptedSignature::Typed { text, .. } => text.trim().is_empty(),
        AdoptedSignature::Drawn { data_url } | AdoptedSignature::Image { data_url } => {
            data_url.is_empty()
        }
    }
}

/// A packet stores each signer's mark in full, so an image has a size limit.
fn is_too_large(mark: &AdoptedSignature) -> bool {
    match mark {
        AdoptedSignature::Typed { .. } => false,
        AdoptedSignature::Drawn { data_url } | AdoptedSignature::Image { data_url } => {
            data_url.len() > MAX_MARK_LENGTH
        }
    }
}

fn check_mark(mark: &AdoptedSignature) -> Result<(), PacketError> {
    match mark {
        AdoptedSignature::Typed { text, .. } => {
            if is_longer_than(text, MAX_TYPED_MARK_CHARS) {
                return Err(PacketError::Invalid("a typed signature is too long"));
            }
        }
        AdoptedSignature::Drawn { data_url } | AdoptedSignature::Image { data_url } => {
            if !data_url.starts_with(IMAGE_DATA_URL_PREFIX) {
                return Err(PacketError::Invalid("a signature image is not an image"));
            }
        }
    }
    Ok(())
}

/// The reason someone gave for declining or voiding, trimmed. `None` when
/// they gave none.
pub(super) fn checked_reason(reason: &str) -> Result<Option<String>, PacketError> {
    let reason = reason.trim();
    if is_longer_than(reason, MAX_REASON_CHARS) {
        return Err(PacketError::Invalid("the reason is too long"));
    }
    if reason.is_empty() {
        return Ok(None);
    }
    Ok(Some(reason.to_owned()))
}
