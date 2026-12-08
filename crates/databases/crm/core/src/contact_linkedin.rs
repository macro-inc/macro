use url::Url;

use super::model::CrmError;

/// The longest link accepted, as typed.
const MAX_LINKEDIN_URL_CHARS: usize = 2048;

/// Why a link was refused, for the API and agents; the web app shows its own
/// translated copy.
pub(crate) const INVALID_LINKEDIN_URL: &str =
    "Enter a LinkedIn profile link, like linkedin.com/in/name";

/// A person's LinkedIn profile as stored: `https://www.linkedin.com/in/<slug>`.
/// Accepts the link as people paste it: with or without a scheme, on any
/// subdomain of linkedin.com (www, country, mobile), with a trailing slash,
/// further path segments, a query or a fragment, all of which are dropped.
/// Anything that is not a profile (a company page, another site) is refused.
pub(crate) fn linkedin_profile_url(raw: &str) -> Result<String, CrmError> {
    let invalid = || CrmError::InvalidRequest(INVALID_LINKEDIN_URL.into());
    let text = raw.trim();
    if text.is_empty() || text.chars().count() > MAX_LINKEDIN_URL_CHARS {
        return Err(invalid());
    }

    let has_scheme = text.split_once("://").is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    let url = if has_scheme {
        Url::parse(text)
    } else {
        Url::parse(&format!("https://{text}"))
    }
    .map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }

    let host = url.host_str().ok_or_else(invalid)?;
    if host != "linkedin.com" && !host.ends_with(".linkedin.com") {
        return Err(invalid());
    }

    let mut segments = url.path_segments().ok_or_else(invalid)?;
    let (Some(kind), Some(slug)) = (segments.next(), segments.next()) else {
        return Err(invalid());
    };
    if !kind.eq_ignore_ascii_case("in") || slug.is_empty() {
        return Err(invalid());
    }
    Ok(format!("https://www.linkedin.com/in/{slug}"))
}

#[cfg(test)]
mod test;
