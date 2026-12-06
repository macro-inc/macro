//! A provider's temporary login outage must not park an otherwise valid account.
use imap_engine_core::models::Error;

/// RFC 5530 response codes that decide a login failure.
#[derive(strum::EnumString)]
#[strum(serialize_all = "UPPERCASE", ascii_case_insensitive)]
enum LoginResponseCode {
    AuthenticationFailed,
    Expired,
    AuthorizationFailed,
    PrivacyRequired,
}

pub(super) fn login_failure(response: &str) -> Error {
    // async-imap retains unknown RFC response codes in the information string.
    // Only a leading code is authoritative; diagnostic prose can contain words
    // such as "unavailable" even when the server explicitly rejected the login.
    if let Some((_, code)) =
        lazy_regex::regex_captures!(r#"^(?:code: None, info: Some\(")?\[([^\]]*)\]"#, response)
    {
        return match code.parse() {
            Ok(LoginResponseCode::AuthenticationFailed | LoginResponseCode::Expired) => {
                Error::CredentialsRejected
            }
            Ok(LoginResponseCode::AuthorizationFailed | LoginResponseCode::PrivacyRequired) => {
                Error::Forbidden
            }
            Err(_) => Error::ConnectionUnavailable,
        };
    }
    let normalized = response
        .chars()
        .take(4096)
        .collect::<String>()
        .to_ascii_lowercase();
    let tokens = normalized.split(|c: char| !c.is_ascii_alphanumeric());
    if tokens
        .clone()
        .any(|token| matches!(token, "unavailable" | "serverbug" | "inuse" | "limit"))
        || normalized.contains("user is authenticated but not connected")
    {
        return Error::ConnectionUnavailable;
    }
    if tokens
        .clone()
        .any(|token| matches!(token, "authenticationfailed" | "expired"))
        || [
            "authentication failed",
            "authentication failure",
            "invalid password",
            "invalid credentials",
            "login failed",
            "invalid login",
            "invalid username",
            "unknown user",
            "bad credentials",
            "authentication unsuccessful",
        ]
        .iter()
        .any(|v| normalized.contains(v))
    {
        Error::CredentialsRejected
    } else {
        Error::ConnectionUnavailable
    }
}

#[cfg(test)]
mod test;
