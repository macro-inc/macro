/// The text a Companies search matches. Companies store bare domains
/// (`acme.example`), so a website address typed or pasted in full
/// (`https://www.acme.example/pricing?ref=ad`) narrows to its host. A path or
/// query is cut only from text that reads as an address (a scheme, a leading
/// `www.`, or a dotted first word), so a name such as `Acme / Partners` is
/// searched as typed. `None` when nothing is left to match.
pub(crate) fn company_search_text(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    let mut address = false;
    if let Some((scheme, rest)) = text.split_once("://")
        && is_scheme(scheme)
    {
        text = rest;
        address = true;
    }
    if let Some(rest) = strip_prefix_ignore_ascii_case(text, "www.") {
        text = rest;
        address = true;
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or(text);
    if host.len() < text.len()
        && (address || (host.contains('.') && !host.contains(char::is_whitespace)))
    {
        text = host;
    }
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn is_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn strip_prefix_ignore_ascii_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}
