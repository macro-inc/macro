//! Pages that say their own domain is for sale or parked: a registrar's or
//! marketplace's sale page, or a parking page. Nothing on one names the
//! company, so the resolver treats the whole page like one with no name.

use super::domain_match_tier;

/// Words that name the domain being sold, in the languages sale pages use.
/// Only the singular: "Premium domains for sale" is a marketplace's own page.
/// The French "domaine" and Dutch "domein" also mean an estate, so they count
/// only as "this domain" ("ce domaine", "dit domein") or "nom de domaine".
const DOMAIN_WORDS: &[&str] = &["domain", "domainname", "dominio", "domeinnaam", "domena"];

/// Phrases that put the word before them, or with nothing before them the
/// word after them, up for sale.
const FOR_SALE_PHRASES: &[&[&str]] = &[
    &["for", "sale"],
    &["for", "acquisition"],
    &["for", "purchase"],
    &["zum", "verkauf"],
    &["zu", "verkaufen"],
    &["à", "vendre"],
    &["en", "venta"],
    &["a", "la", "venta"],
    &["te", "koop"],
    &["in", "vendita"],
    &["till", "salu"],
    &["til", "salg"],
    &["na", "sprzedaż"],
];

/// Words that can stand between the domain and the phrase that sells it:
/// "This domain may be for sale", "Premium domain name available for
/// acquisition", "Diese Domain steht eventuell zum Verkauf".
const BETWEEN_WORDS: &[&str] = &[
    "is",
    "ist",
    "est",
    "es",
    "está",
    "may",
    "be",
    "now",
    "currently",
    "name",
    "naam",
    "available",
    "peut-être",
    "puede",
    "estar",
    "steht",
    "staat",
    "eventuell",
    "möglicherweise",
    "mogelijk",
];

/// Offers of the domain on a sale page, wherever they stand in it.
const DOMAIN_OFFERS: &[&[&str]] = &[
    &["buy", "this", "domain"],
    &["buy", "this", "expired", "domain"],
    &["buy", "the", "domain"],
    &["bid", "on", "the", "domain"],
    &["get", "this", "domain"],
    &["inquire", "about", "this", "domain"],
    &["make", "an", "offer", "on", "this", "domain"],
    &["diese", "domain", "kaufen"],
];

/// Separators that split a page title into the parts a sale page puts its
/// notice in.
const SEGMENT_SEPARATORS: &[char] = &['|', '–', '—', '·', '•', '»', ':'];

/// Whether `text` says the page's domain is for sale or parked. A page that
/// also carries the domain's own brand (`stem`) as one of its parts ("Acme -
/// Buy the domain name you need" on `acme.example`) is the company's own
/// page, not a sale page.
pub(super) fn is_domain_for_sale_page(text: &str, stem: &str) -> bool {
    let parts: Vec<&str> = text
        .split(" - ")
        .flat_map(|part| part.split(SEGMENT_SEPARATORS))
        .collect();
    let carries_the_brand = std::iter::once(text)
        .chain(parts.iter().copied())
        .any(|part| {
            !is_bare_domain(&part.trim().to_lowercase()) && domain_match_tier(part, stem) >= 3
        });
    if carries_the_brand {
        return false;
    }

    let segments: Vec<Vec<String>> = parts
        .into_iter()
        .map(sale_words)
        .filter(|words| !words.is_empty())
        .collect();
    let names_a_bare_domain = segments.len() == 2
        && segments
            .iter()
            .any(|words| matches!(words.as_slice(), [word] if is_bare_domain(word)));
    segments.iter().any(|words| {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        sells_the_domain(&words)
            || (names_a_bare_domain && is_sale_phrase_alone(&words))
            || offers_the_domain(&words)
            || is_parking_notice(&words)
    })
}

fn sale_words(segment: &str) -> Vec<String> {
    segment
        .split_whitespace()
        .map(|word| {
            word.trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_lowercase()
        })
        .flat_map(|word| match word.as_str() {
            "for-sale" => vec!["for".to_string(), "sale".to_string()],
            _ => vec![word],
        })
        .filter(|word| !word.is_empty())
        .collect()
}

/// "northwind.example is for sale", "This domain may be for sale", "For sale
/// domain": a for-sale phrase whose subject is the domain. The nearest word
/// before the phrase is its subject ("Homes for sale"); only a phrase that
/// opens the segment takes the word after it.
fn sells_the_domain(words: &[&str]) -> bool {
    (0..words.len()).any(|start| {
        let Some(phrase) = FOR_SALE_PHRASES
            .iter()
            .find(|phrase| words[start..].starts_with(phrase))
        else {
            return false;
        };
        match words[..start]
            .iter()
            .rposition(|word| !BETWEEN_WORDS.contains(word))
        {
            Some(subject) => names_the_domain(words, subject),
            None => {
                let after = start + phrase.len();
                after < words.len() && names_the_domain(words, after)
            }
        }
    })
}

/// "For sale" as a part of its own, beside the one other part, a bare domain
/// ("northwind.example | For sale").
fn is_sale_phrase_alone(words: &[&str]) -> bool {
    let words: Vec<&str> = words
        .iter()
        .copied()
        .filter(|word| !BETWEEN_WORDS.contains(word))
        .collect();
    FOR_SALE_PHRASES.contains(&words.as_slice())
}

/// "Buy northwind.example", "Buy this expired domain", "Bid on the domain",
/// "Make an offer on northwind.example", "Premium domain".
fn offers_the_domain(words: &[&str]) -> bool {
    matches!(words, [buy, domain, ..] if *buy == "buy" && is_bare_domain(domain))
        || words.windows(5).any(|window| {
            matches!(window, ["make", "an", "offer", "on", domain] if is_bare_domain(domain))
        })
        || DOMAIN_OFFERS
            .iter()
            .any(|phrase| words.windows(phrase.len()).any(|window| window == *phrase))
        || matches!(
            words,
            ["premium", "domain"]
                | ["premium", "domain", "name"]
                | ["premium", "expired", "domain"]
                | ["premium", "real", "estate", "domain"]
        )
}

/// "Parked domain", "This domain name is parked", "Parked at Examplehost".
fn is_parking_notice(words: &[&str]) -> bool {
    let parked_after_domain = words.iter().enumerate().any(|(index, word)| {
        *word == "parked"
            && words[..index]
                .iter()
                .rposition(|word| !BETWEEN_WORDS.contains(word))
                .is_some_and(|subject| names_the_domain(words, subject))
    });
    words.windows(2).any(|pair| pair == ["parked", "domain"])
        || parked_after_domain
        || matches!(words, ["parked", by, _] if ["at", "with"].contains(by))
}

fn names_the_domain(words: &[&str], index: usize) -> bool {
    let word = words[index];
    let preceded_by = |before: &[&str]| words[..index].ends_with(before);
    DOMAIN_WORDS.contains(&word)
        || is_bare_domain(word)
        || (word == "domaine" && (preceded_by(&["ce"]) || preceded_by(&["nom", "de"])))
        || (word == "domein" && (preceded_by(&["dit"]) || preceded_by(&["deze"])))
}

/// A domain name standing alone, such as `northwind.example`.
fn is_bare_domain(word: &str) -> bool {
    let labels: Vec<&str> = word.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|ch| ch.is_alphanumeric() || ch == '-')
        })
        && labels
            .last()
            .is_some_and(|tld| tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic))
}
