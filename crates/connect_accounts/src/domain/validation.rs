//! What a customer or the operator may type into an account.

use connect_core::domain::{Error, models::validate_origin};

const MAX_KEY_NAME_CHARS: usize = 100;
/// An account name's longest form, in characters.
const MAX_NAME_CHARS: usize = 200;

/// A label people typed: no control characters, which PostgreSQL refuses
/// (NUL) or which would break a page or a log line.
fn printable(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// An account name, trimmed: `invalid_name` when blank, too long or not
/// printable.
pub fn valid_name(name: &str) -> Result<String, Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || !printable(name) {
        return Err(Error::InvalidRequest("invalid_name"));
    }
    Ok(name.to_owned())
}

/// At least one redirect origin, each one valid.
pub fn valid_origins(origins: &[String]) -> Result<(), Error> {
    if origins.is_empty() {
        return Err(Error::InvalidRequest("redirect_origin_required"));
    }
    origins
        .iter()
        .try_for_each(|origin| validate_origin(origin))
}

/// An email address, trimmed: `invalid_billing_email` otherwise.
pub fn valid_billing_email(email: &str) -> Result<String, Error> {
    let email = email.trim();
    if !email_address::EmailAddress::is_valid(email) {
        return Err(Error::InvalidRequest("invalid_billing_email"));
    }
    Ok(email.to_owned())
}

/// A key's label; blank is no label.
pub fn valid_key_name(name: Option<&str>) -> Result<Option<String>, Error> {
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    if name.is_some_and(|name| name.chars().count() > MAX_KEY_NAME_CHARS || !printable(name)) {
        return Err(Error::InvalidRequest("invalid_key_name"));
    }
    Ok(name.map(str::to_owned))
}
