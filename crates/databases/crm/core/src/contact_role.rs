use super::model::CrmError;

/// The longest role accepted, once its spacing is tidied.
pub(crate) const MAX_CONTACT_ROLE_CHARS: usize = 100;

/// A person's role at their company as stored: the text as typed, trimmed,
/// with each run of spaces or line breaks made one space. A blank role is
/// refused (clearing removes it), and so is one over
/// [`MAX_CONTACT_ROLE_CHARS`].
pub(crate) fn contact_role(raw: &str) -> Result<String, CrmError> {
    let role = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if role.is_empty() {
        return Err(CrmError::InvalidRequest("role must not be empty".into()));
    }
    if role.chars().count() > MAX_CONTACT_ROLE_CHARS {
        return Err(CrmError::InvalidRequest(format!(
            "role must be at most {MAX_CONTACT_ROLE_CHARS} characters"
        )));
    }
    Ok(role)
}
