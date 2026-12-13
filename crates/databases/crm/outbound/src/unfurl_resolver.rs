//! [`CompanyMetadataResolver`] adapter that fetches metadata via the
//! [`unfurl_core`] crate.
//!
//! Resolves `https://{domain}` through an [`UnfurlService`] and maps the
//! extracted tags onto a [`DomainMetadata`]:
//!
//! | unfurl source                                      | DomainMetadata field |
//! |----------------------------------------------------|----------------------|
//! | site-name meta tags, else cleaned page title       | `name`               |
//! | `description` (`og:description`)                   | `description`        |
//! | `favicon_url`                                      | `icon_url`           |
//!
//! `name` prefers explicit site-name metadata (`og:site_name`,
//! `application-name`, `apple-mobile-web-app-title`) before falling back to
//! `og:title` / `<title>`, stripping page-title separators (also one left at
//! either end, as in `Acme -`), boilerplate labels (`Welcome`, `Home`,
//! `Official Website`, …), URLs, and error interstitials without changing the
//! shared unfurl title behaviour other features use. Text that names
//! something other than the company (a placeholder, a menu or navigation
//! word, WordPress's default name or tagline, a platform, web host or
//! registrar, a parked, for-sale, default or host placeholder page, a bot
//! check or block page, page furniture, a call to action, gambling spam) is
//! refused like a missing site name unless it matches the domain, and a name
//! said twice is said once. A maintenance notice is cut down to the company's
//! name it carries ("Acme is under maintenance"), and a sign-in page, a social
//! network page or an image caption ("Acme logo") to the name it carries when
//! that name matches the domain. A platform's name stays when the fetch was
//! redirected to the platform's own home page.
//!
//! Failures (network errors, SSRF-blocked redirects, parse errors,
//! non-HTML responses) are logged and surfaced as
//! [`DomainResolution::Unavailable`], so the domain is retried a bounded
//! number of times instead of cached empty on a transient error.

use std::{cmp::Reverse, collections::HashMap, sync::Arc};

use crm_core::{
    company_metadata_resolver::{CompanyMetadataResolver, DomainResolution},
    model::DomainMetadata,
};
use unfurl_core::{
    models::GetUnfurlResponse,
    ports::{FINAL_URL_TAG, UnfurlService},
    url_parsers::parse_custom_title,
};

mod for_sale_pages;
mod not_company_names;
#[cfg(test)]
mod test;

use for_sale_pages::is_domain_for_sale_page;
use not_company_names::{
    collapse_repeated_phrase, cut_to_company_name, is_gambling_spam, is_hosting_placeholder_page,
    is_subdomain, names_something_else,
};

const SITE_NAME_TAGS: &[&str] = &[
    "property:og:site_name",
    "name:og:site_name",
    "name:application-name",
    "name:apple-mobile-web-app-title",
];

const PAGE_TITLE_TAGS: &[&str] = &["property:og:title", "title", "name:twitter:title"];

const STRONG_SEPARATORS: &[&str] = &[
    " | ", " ｜ ", " — ", " – ", " · ", " • ", " :: ", " » ", " › ", " // ",
];

/// Split only when the parts read as a name and something else (see
/// `split_weak_separators`).
const WEAK_SEPARATORS: [&str; 2] = [" - ", ": "];

/// The characters of [`STRONG_SEPARATORS`] and [`WEAK_SEPARATORS`],
/// with the comma, slash and tilde titles also use between a name and the rest.
const EDGE_SEPARATORS: &[char] = &[
    '|', '｜', '-', '–', '—', ':', '·', '•', ',', '/', '»', '«', '›', '‹', '~',
];

const INTERSTITIAL_PREFIXES: &[&str] = &[
    "attention required!",
    "just a moment",
    "access denied",
    "403 forbidden",
    "403 error",
    "404 not found",
    "404 error",
    "page not found",
    "502 bad gateway",
    "503 service",
    "domain parked",
    "parked domain",
    "this domain is for sale",
    "this domain has expired",
    "this domain is registered at",
    "domain registered at",
    "claim your brand",
    "index of /",
    "account suspended",
    "this account has been suspended",
    "domain default page",
    "domain expired",
    "suspended domain",
    "this domain name has expired",
    "welcome to nginx",
    "apache2 ubuntu default page",
    "apache2 debian default page",
    "iis windows server",
    "update your browser",
    "please update your browser",
    "upgrade your browser",
    "your browser is out of date",
    "your browser is not supported",
    "unsupported browser",
];

const INTERSTITIAL_SUFFIXES: &[&str] = &[" is for sale", " domain for sale", " domain is for sale"];

const BOILERPLATE_LABELS: &[&str] = &[
    "welcome",
    "welcome back",
    "our website",
    "our site",
    "my website",
    "home",
    "home page",
    "homepage",
    "main",
    "main page",
    "index",
    "start",
    "official site",
    "official website",
    "official homepage",
    "official page",
    "coming soon",
    "website coming soon",
    "launching soon",
    "under construction",
    "site under construction",
    "maintenance",
    "sign in",
    "signin",
    "log in",
    "login",
    "sign up",
    "signup",
    "register",
    "portal",
    "client portal",
    "customer portal",
    "about",
    "about us",
    "contact",
    "contact us",
    "just a moment",
    "attention required",
    "access denied",
    "page not found",
    "not found",
    "404",
    "404 not found",
    "403",
    "403 forbidden",
    "502 bad gateway",
    "503 service unavailable",
    "domain parked",
    "parked domain",
    "error",
    "untitled",
    "loading",
    "redirecting",
    "site ready",
];

const LEGAL_SUFFIXES: &[&str] = &[
    "inc",
    "llc",
    "llp",
    "lp",
    "ltd",
    "limited",
    "corp",
    "corporation",
    "co",
    "company",
    "gmbh",
    "plc",
    "ag",
    "sa",
    "bv",
    "na",
];

const TRAILING_LEGAL_PUNCTUATION: &[&str] = &[
    ", Inc.", ", Inc", ", LLC", ", L.L.C.", ", LLP", ", L.L.P.", ", LP", ", L.P.", ", Ltd.",
    ", Ltd", ", Corp.", ", Corp", ", PLC", ", P.L.C.", ", N.A.", ", S.A.", ", B.V.", ", GmbH",
    ", AG",
];

const NON_SENTENCE_ABBREVIATIONS: &[&str] = &[
    "st", "dr", "mr", "mrs", "ms", "mt", "co", "corp", "inc", "ltd", "vs", "no",
];

const NAME_CONNECTORS: &[&str] = &[
    "of", "and", "the", "for", "in", "on", "to", "by", "de", "la", "le", "du", "des", "van", "von",
    "der", "den", "&", "+",
];

const TRAILING_SITE_SUFFIXES: &[&str] =
    &[" official website", " official site", " official homepage"];

/// Adapter that resolves [`DomainMetadata`] by unfurling
/// `https://{domain}`. Holds the underlying [`UnfurlService`] behind an
/// [`Arc`] so the resolver itself is cheap to [`Clone`].
pub struct UnfurlCompanyMetadataResolver<U> {
    unfurl_service: Arc<U>,
}

// Manual Clone impl — `#[derive(Clone)]` would require `U: Clone` even
// though we only hold `Arc<U>`. The Arc clone is always cheap regardless
// of whether the inner type is Clone.
impl<U> Clone for UnfurlCompanyMetadataResolver<U> {
    fn clone(&self) -> Self {
        Self {
            unfurl_service: Arc::clone(&self.unfurl_service),
        }
    }
}

impl<U> UnfurlCompanyMetadataResolver<U>
where
    U: UnfurlService,
{
    /// Build a resolver around an existing unfurl service.
    pub fn new(unfurl_service: Arc<U>) -> Self {
        Self { unfurl_service }
    }
}

impl<U> CompanyMetadataResolver for UnfurlCompanyMetadataResolver<U>
where
    U: UnfurlService,
{
    // The domain stays out of the span: it can come from an imported record.
    #[tracing::instrument(skip_all)]
    async fn resolve(&self, domain: &str) -> DomainResolution {
        let url = format!("https://{domain}");
        match self.unfurl_service.meta_tags(&url).await {
            Ok(tags) => {
                let response = GetUnfurlResponse::new(&url, &tags);
                let name = resolve_company_name(domain, &url, &tags);

                DomainResolution::Resolved(Box::new(DomainMetadata {
                    name,
                    description: response.description.as_deref().and_then(decoded_text),
                    icon_url: response.favicon_url,
                    ..Default::default()
                }))
            }
            // The error quotes the URL, which names the domain.
            Err(_) => {
                tracing::warn!(
                    error.kind = "unfurl",
                    "unfurl failed; domain metadata unavailable"
                );
                DomainResolution::Unavailable
            }
        }
    }
}

/// Whether today's rules refuse `name` as the company name of `domain`, read
/// the way a site's own name is. A re-resolve clears such a stored name when
/// the site gives no other. A name that spells the domain's brand ("Portal" on
/// `portal.example`) is never refused, whatever list it is on; on a
/// subdomain the brand is the parent's, such as a platform hosting the site.
pub fn refuses_company_name(domain: &str, name: &str) -> bool {
    let url = format!("https://{domain}");
    let stem = domain_stem(domain);
    let spells_the_domain = !is_subdomain(domain) && domain_match_tier(name, &stem) >= 3;
    !spells_the_domain && extract_brand_from_text(name, domain, &url, &stem, true).is_none()
}

/// `raw` with HTML character references decoded and whitespace collapsed, or
/// `None` when nothing is left.
fn decoded_text(raw: &str) -> Option<String> {
    let decoded = html_escape::decode_html_entities(raw);
    let normalized = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    (!normalized.is_empty()).then_some(normalized)
}

/// The company name of `domain` from the tags fetched at `url`. Name rules
/// that depend on where the page came from read the URL the fetch ended on
/// after redirects, which the tags carry under [`FINAL_URL_TAG`].
fn resolve_company_name(domain: &str, url: &str, tags: &HashMap<String, String>) -> Option<String> {
    let stem = domain_stem(domain);
    let served_from = tags.get(FINAL_URL_TAG).map_or(url, String::as_str);

    for tag in SITE_NAME_TAGS {
        if let Some(raw) = tag_value(tags, tag)
            && let Some(name) = extract_brand_from_text(raw, domain, served_from, &stem, true)
        {
            return Some(name);
        }
    }

    if let Some(custom_title) = parse_custom_title(url)
        && let Some(name) = extract_brand_from_text(&custom_title, domain, served_from, &stem, true)
    {
        return Some(name);
    }

    // Compare all available page-title tags so a `<title>` carrying the brand
    // suffix beats an `og:title` that contains only a marketing slogan, and
    // drop unseparated pure-slogan titles that do not match the domain.
    PAGE_TITLE_TAGS
        .iter()
        .enumerate()
        .filter_map(|(priority, tag)| {
            let raw = tag_value(tags, tag)?;
            let name = extract_brand_from_text(raw, domain, served_from, &stem, false)?;
            let tier = domain_match_tier(&name, &stem);
            let tagline = looks_like_tagline(&name);
            if tier == 0 && tagline {
                return None;
            }

            Some((name, (tier, !tagline, Reverse(priority))))
        })
        .max_by_key(|(_, score)| *score)
        .map(|(name, _)| name)
}

fn tag_value<'a>(tags: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    if let Some(value) = tags.get(key) {
        return Some(value.as_str());
    }

    tags.iter()
        .find(|(existing_key, _)| existing_key.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.as_str())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CleanedPart {
    Dropped,
    LowercaseDomain,
}

fn extract_brand_from_text(
    raw: &str,
    domain: &str,
    url: &str,
    stem: &str,
    is_site_name: bool,
) -> Option<String> {
    let normalized = decoded_text(raw)?;
    if is_http_url(&normalized, url)
        || is_lowercase_bare_domain(&normalized, domain)
        || is_interstitial_text(&normalized)
        || is_gambling_spam(&normalized, stem)
        || is_domain_for_sale_page(&normalized, stem)
        || is_hosting_placeholder_page(&normalized, stem)
    {
        return None;
    }

    // On a single-segment value, reject capitalized bare domains in `og:site_name`
    // only when they carry no brand styling? No: `"Booking.com"` has uppercase
    // styling, whereas `"acme.com"` was already rejected above.
    let strong_parts = split_strong_separators(&normalized);
    let mut segments = Vec::with_capacity(strong_parts.len());
    let mut saw_lowercase_domain_slot = false;

    for part in strong_parts {
        match clean_segment(part, domain, url) {
            Ok(cleaned) => segments.push(cleaned),
            Err(CleanedPart::LowercaseDomain) => saw_lowercase_domain_slot = true,
            Err(CleanedPart::Dropped) => {}
        }
    }

    if segments.len() == 1 {
        let single = segments.remove(0);
        let (weak_segments, weak_saw_domain) =
            split_weak_separators(&single, domain, url, stem, is_site_name);
        segments = weak_segments;
        saw_lowercase_domain_slot |= weak_saw_domain;
    }

    let chosen = pick_brand_segment(&segments, stem)?;

    // In `<domain> | <tagline>` (e.g. `acme.example | A new way of working`),
    // the lowercase domain occupied the brand slot; fall back to `None` rather
    // than persisting an unrelated tagline as the company name.
    if saw_lowercase_domain_slot && domain_match_tier(&chosen, stem) == 0 {
        return None;
    }

    Some(chosen)
}

fn split_strong_separators(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;

    loop {
        let next_match = STRONG_SEPARATORS
            .iter()
            .filter_map(|sep| rest.find(sep).map(|idx| (idx, sep.len())))
            .min_by_key(|(idx, _)| *idx);

        match next_match {
            Some((idx, sep_len)) => {
                if let Some(before) = rest.get(..idx) {
                    parts.push(before);
                }
                rest = rest.get(idx + sep_len..).unwrap_or_default();
            }
            None => {
                parts.push(rest);
                break;
            }
        }
    }

    parts
}

fn split_weak_separators(
    segment: &str,
    domain: &str,
    url: &str,
    stem: &str,
    is_site_name: bool,
) -> (Vec<String>, bool) {
    for sep in WEAK_SEPARATORS {
        if !segment.contains(sep) {
            continue;
        }

        let raw_parts: Vec<&str> = segment.split(sep).collect();
        let mut cleaned_parts = Vec::with_capacity(raw_parts.len());
        // Whether to split is judged on the parts before page text is cut from
        // them, so a cut never changes it.
        let mut uncut_parts = Vec::with_capacity(raw_parts.len());
        let mut dropped_non_brand = false;
        let mut saw_lowercase_domain = false;

        for part in raw_parts {
            match clean_segment_uncut(part, domain, url)
                .and_then(|uncut| Ok((cut_segment(uncut.clone(), domain, url)?, uncut)))
            {
                Ok((cleaned, uncut)) => {
                    cleaned_parts.push(cleaned);
                    uncut_parts.push(uncut);
                }
                Err(CleanedPart::LowercaseDomain) => {
                    dropped_non_brand = true;
                    saw_lowercase_domain = true;
                }
                Err(CleanedPart::Dropped) => dropped_non_brand = true,
            }
        }

        if cleaned_parts.is_empty() {
            return (Vec::new(), saw_lowercase_domain);
        }

        if let Some(first) = cleaned_parts.first()
            && cleaned_parts.len() > 1
            && first.split_whitespace().nth(1).is_some()
            && cleaned_parts
                .iter()
                .all(|part| part.to_lowercase() == first.to_lowercase())
        {
            return (vec![first.clone()], saw_lowercase_domain);
        }

        if dropped_non_brand {
            if cleaned_parts.len() == 1
                && sep == " - "
                && cleaned_parts
                    .first()
                    .is_some_and(|only| only.contains(": "))
            {
                let remaining = cleaned_parts.remove(0);
                let (nested, nested_domain) =
                    split_weak_separators(&remaining, domain, url, stem, is_site_name);
                return (nested, saw_lowercase_domain || nested_domain);
            }

            return (cleaned_parts, saw_lowercase_domain);
        }

        let total_words: usize = uncut_parts
            .iter()
            .map(|part| part.split_whitespace().count())
            .sum();
        let tiers: Vec<u8> = uncut_parts
            .iter()
            .map(|part| domain_match_tier(part, stem))
            .collect();
        let has_distinct_domain_match = tiers.iter().max() != tiers.iter().min();

        let should_split = if is_site_name {
            total_words >= 5 || (has_distinct_domain_match && total_words >= 4)
        } else {
            sep == ": " || has_distinct_domain_match || total_words >= 4
        };

        if should_split {
            return (cleaned_parts, saw_lowercase_domain);
        }
    }

    (vec![segment.to_string()], false)
}

fn clean_segment(segment: &str, domain: &str, url: &str) -> Result<String, CleanedPart> {
    cut_segment(clean_segment_uncut(segment, domain, url)?, domain, url)
}

fn clean_segment_uncut(segment: &str, domain: &str, url: &str) -> Result<String, CleanedPart> {
    let mut text = strip_trailing_ellipsis(trim_separators(segment));
    if text.is_empty()
        || is_boilerplate_label(text)
        || is_http_url(text, url)
        || is_interstitial_text(text)
        || names_something_else(text, domain, url)
    {
        return Err(CleanedPart::Dropped);
    }

    if is_lowercase_bare_domain(text, domain) {
        return Err(CleanedPart::LowercaseDomain);
    }

    let welcome_prefix = "welcome to ";
    if text
        .get(..welcome_prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(welcome_prefix))
        && let Some(after_welcome) = text.get(welcome_prefix.len()..)
    {
        text = after_welcome.trim().trim_end_matches('!').trim();
    }

    for suffix in TRAILING_SITE_SUFFIXES {
        if text.len() > suffix.len() {
            let split_at = text.len() - suffix.len();
            if text
                .get(split_at..)
                .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
                && let Some(before_suffix) = text.get(..split_at)
            {
                text = before_suffix.trim_end_matches(|ch: char| {
                    ch.is_whitespace() || matches!(ch, '-' | '–' | '—' | ':' | '|' | ',')
                });
                break;
            }
        }
    }

    let text = trim_separators(strip_trailing_ellipsis(text));
    let collapsed = collapse_repeated_phrase(text, &domain_stem(domain));
    let text = collapsed.as_deref().unwrap_or(text);
    if text.is_empty()
        || is_boilerplate_label(text)
        || is_http_url(text, url)
        || is_interstitial_text(text)
        || names_something_else(text, domain, url)
    {
        return Err(CleanedPart::Dropped);
    }

    if is_lowercase_bare_domain(text, domain) {
        return Err(CleanedPart::LowercaseDomain);
    }

    Ok(text.to_string())
}

/// `text` with page text around the company's name cut away
/// ([`cut_to_company_name`]), judged again like a segment. A segment the weak
/// separators may still split is cut part by part there, and stays whole when
/// they leave it whole.
fn cut_segment(text: String, domain: &str, url: &str) -> Result<String, CleanedPart> {
    if WEAK_SEPARATORS.iter().any(|sep| text.contains(sep)) {
        return Ok(text);
    }
    let cut = cut_to_company_name(&text, domain).ok_or(CleanedPart::Dropped)?;
    if *cut == *text {
        return Ok(text);
    }
    let cut = trim_separators(strip_trailing_ellipsis(&cut));
    let collapsed = collapse_repeated_phrase(cut, &domain_stem(domain));
    let cut = collapsed.as_deref().unwrap_or(cut);
    if cut.is_empty()
        || is_boilerplate_label(cut)
        || is_http_url(cut, url)
        || is_interstitial_text(cut)
        || names_something_else(cut, domain, url)
    {
        return Err(CleanedPart::Dropped);
    }
    if is_lowercase_bare_domain(cut, domain) {
        return Err(CleanedPart::LowercaseDomain);
    }
    Ok(cut.to_string())
}

/// `text` without whitespace and separators at either end: a page title whose
/// other side is empty leaves one ("Acme -", "| Acme", ":: Acme ::"). Guillemets
/// that open and close the name are quotation marks and stay.
pub(super) fn trim_separators(text: &str) -> &str {
    let quoted = text.contains('«') && text.contains('»');
    text.trim_matches(|ch: char| {
        ch.is_whitespace()
            || (EDGE_SEPARATORS.contains(&ch) && !(quoted && matches!(ch, '«' | '»')))
    })
}

fn strip_trailing_ellipsis(text: &str) -> &str {
    if let Some(stripped) = text.strip_suffix('…') {
        return stripped.trim_end();
    }

    if text.ends_with("..") {
        return text.trim_end_matches('.').trim_end();
    }

    text
}

fn is_boilerplate_label(text: &str) -> bool {
    let trimmed = label_key(text);

    trimmed.is_empty() || BOILERPLATE_LABELS.contains(&trimmed.as_str())
}

fn label_key(text: &str) -> String {
    text.trim_matches(|ch: char| {
        ch.is_whitespace() || matches!(ch, '!' | '.' | '?' | '…' | '-' | ':')
    })
    .to_lowercase()
}

fn is_http_url(text: &str, url: &str) -> bool {
    let trimmed = text.trim_matches('/').trim();
    if trimmed.eq_ignore_ascii_case(url.trim_end_matches('/')) {
        return true;
    }

    let lower = trimmed.to_ascii_lowercase();

    lower.starts_with("http://") || lower.starts_with("https://")
}

fn is_lowercase_bare_domain(text: &str, domain: &str) -> bool {
    let trimmed = text.trim_matches('/').trim();
    if trimmed.chars().any(char::is_uppercase) {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();
    let bare_domain = domain.trim_matches('.').to_ascii_lowercase();
    let www_domain = format!("www.{bare_domain}");

    lower == bare_domain || lower == www_domain
}

fn is_interstitial_text(text: &str) -> bool {
    let lower = text
        .trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, '!' | '.' | '?'))
        .to_lowercase();

    let raw_lower = text.trim().to_lowercase();

    INTERSTITIAL_PREFIXES
        .iter()
        .any(|prefix| raw_lower.starts_with(prefix) || lower.starts_with(prefix))
        || INTERSTITIAL_SUFFIXES
            .iter()
            .any(|suffix| lower.ends_with(suffix))
}

fn pick_brand_segment(segments: &[String], stem: &str) -> Option<String> {
    segments
        .iter()
        .enumerate()
        .max_by_key(|(index, segment)| {
            let tier = domain_match_tier(segment, stem);
            let tagline = looks_like_tagline(segment);
            let words = segment.split_whitespace().count();
            let domain_conciseness = if tier > 0 { Reverse(words) } else { Reverse(0) };

            (
                tier,
                !tagline,
                words <= 4,
                domain_conciseness,
                Reverse(*index),
            )
        })
        .map(|(_, segment)| segment.clone())
}

fn domain_stem(domain: &str) -> String {
    let trimmed = domain.trim().trim_matches('.');
    let without_www = trimmed
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("www."))
        .and_then(|_| trimmed.get(4..))
        .unwrap_or(trimmed);
    let registrable = psl::domain_str(without_www).unwrap_or(without_www);
    let brand_label = registrable.split('.').next().unwrap_or_default();

    compact_alnum(brand_label)
}

fn compact_alnum(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn domain_match_tier(segment: &str, stem: &str) -> u8 {
    if stem.is_empty() {
        return 0;
    }

    let compact = compact_alnum(segment);
    if compact.is_empty() {
        return 0;
    }

    if compact == stem {
        return 4;
    }

    let core = strip_company_affixes_compact(segment);
    if !core.is_empty() && core == stem {
        return 3;
    }

    let word_count = segment.split_whitespace().count();
    let stem_in_segment = stem.len() >= 3 && compact.contains(stem) && word_count <= 5;
    let segment_in_stem = compact.len() >= 3 && stem.contains(&compact);
    if stem_in_segment || segment_in_stem {
        return 2;
    }

    if stem.len() >= 4 {
        let word_tokens: Vec<String> = segment
            .split_whitespace()
            .map(compact_alnum)
            .filter(|token| !token.is_empty())
            .collect();

        let single_token_matches = word_tokens
            .iter()
            .any(|token| token.len() >= 4 && stem.contains(token));
        let pair_matches = word_tokens.windows(2).any(|pair| {
            let [left, right] = pair else {
                return false;
            };
            let joined = format!("{left}{right}");
            joined.len() >= 4 && stem.contains(&joined)
        });

        if single_token_matches || pair_matches {
            return 1;
        }
    }

    0
}

fn strip_company_affixes_compact(segment: &str) -> String {
    let mut tokens: Vec<String> = segment
        .split_whitespace()
        .map(compact_alnum)
        .filter(|token| !token.is_empty())
        .collect();

    if tokens.first().is_some_and(|first| first == "the") && tokens.len() > 1 {
        tokens.remove(0);
    }

    while tokens.len() > 1
        && tokens
            .last()
            .is_some_and(|last| LEGAL_SUFFIXES.contains(&last.as_str()))
    {
        tokens.pop();
    }

    tokens.concat()
}

fn looks_like_tagline(segment: &str) -> bool {
    let words: Vec<&str> = segment.split_whitespace().collect();
    if words.len() >= 6 || segment.chars().count() > 48 {
        return true;
    }

    let without_legal = strip_trailing_legal_punctuation(segment);
    if has_sentence_period(&without_legal)
        || without_legal.contains(", ")
        || without_legal.contains("; ")
        || without_legal.contains('!')
        || without_legal.contains('?')
    {
        return true;
    }

    if words.len() >= 3 {
        let lowercase_prose_words = words
            .iter()
            .skip(1)
            .filter(|word| {
                let cleaned = word.trim_matches(|ch: char| !ch.is_alphanumeric());
                let lower = cleaned.to_lowercase();
                !cleaned.is_empty()
                    && !NAME_CONNECTORS.contains(&lower.as_str())
                    && cleaned
                        .chars()
                        .next()
                        .is_some_and(|first| first.is_lowercase())
            })
            .count();

        if lowercase_prose_words >= 2 {
            return true;
        }
    }

    false
}

fn has_sentence_period(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();

    words
        .iter()
        .take(words.len().saturating_sub(1))
        .any(|word| {
            let Some(stem) = word.strip_suffix('.') else {
                return false;
            };
            if stem.contains('.') {
                return false;
            }
            let alpha: String = stem
                .chars()
                .filter(|ch| ch.is_alphabetic())
                .flat_map(char::to_lowercase)
                .collect();

            alpha.chars().count() >= 2 && !NON_SENTENCE_ABBREVIATIONS.contains(&alpha.as_str())
        })
}

fn strip_trailing_legal_punctuation(segment: &str) -> String {
    let mut text = segment.trim().to_string();
    for suffix in TRAILING_LEGAL_PUNCTUATION {
        if text.len() > suffix.len() {
            let split_at = text.len() - suffix.len();
            if text
                .get(split_at..)
                .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
            {
                text.truncate(split_at);
                break;
            }
        }
    }

    text
}
