//! Site-name text that names something other than the company: a
//! placeholder, WordPress's default name or tagline, a platform or registrar,
//! a hosting default page, page furniture, a call to action or spam, and a
//! name said twice.

use super::{compact_alnum, domain_match_tier, domain_stem, is_boilerplate_label, label_key};

/// Whole names a site builder or app shell leaves in place, or that name the
/// page rather than the company ("Home" in other languages). Like the other
/// whole-name refusals below, they stand unless the domain carries the same
/// word, so a company really called "Default" on its own domain keeps its name.
const PLACEHOLDER_NAMES: &[&str] = &[
    "null",
    "undefined",
    "default",
    "default page",
    "document",
    "untitled document",
    "placeholder",
    "sample page",
    "example domain",
    "website",
    "app",
    "blog",
    "my blog",
    "my site",
    "mysite",
    "my wordpress",
    "back to top",
    "index.htm",
    "index.html",
    "index.php",
    "accueil",
    "startseite",
    "startsida",
    "forside",
    "hjem",
    "hem",
    "welkom",
    "etusivu",
    "inicio",
    "início",
    "головна",
    "главная",
    "ana sayfa",
    "anasayfa",
    "strona główna",
    "página inicial",
];

/// Platforms whose own name a site they host can carry. Compared as the whole
/// name with punctuation and spacing ignored, with or without the platform's
/// domain suffix ("Platform.com"), like [`DOMAIN_SELLERS`].
const PLATFORM_NAMES: &[&str] = &[
    "Adobe Portfolio",
    "Behance",
    "Blogger",
    "Canva",
    "Cargo",
    "Carrd",
    "Dribbble",
    "Etsy",
    "Facebook",
    "Framer",
    "GitHub",
    "Gmail",
    "Google",
    "Instagram",
    "Jimdo",
    "LinkedIn",
    "Linktree",
    "Medium",
    "Nexudus",
    "Notion",
    "Shopify",
    "Squarespace",
    "Strikingly",
    "Substack",
    "TeePublic",
    "ThemeForest",
    "TikTok",
    "Tumblr",
    "Twitter",
    "Webflow",
    "Weebly",
    "Wix",
    "WordPress",
    "YouTube",
];

/// Registrars and domain marketplaces whose name a parked, lapsed or for-sale
/// domain shows.
const DOMAIN_SELLERS: &[&str] = &[
    "Afternic",
    "BrandBucket",
    "DomainMarket",
    "DropCatch",
    "Dynadot",
    "Epik",
    "ExpiredDomains",
    "GoDaddy",
    "HugeDomains",
    "Namecheap",
    "Nameify",
    "NameSilo",
    "Porkbun",
    "Safenames",
    "Sedo",
    "Spaceship",
];

/// The other words of the names and taglines WordPress gives a new site ("My
/// WordPress Blog", "Just another WordPress site", "Un site utilisant
/// WordPress", "Eine weitere WordPress-Website") in English and the main
/// European languages. A name made only of these and "WordPress" is
/// WordPress's default.
const WORDPRESS_DEFAULT_WORDS: &[&str] = &[
    "a",
    "an",
    "my",
    "just",
    "another",
    "site",
    "website",
    "blog",
    "weblog",
    "un",
    "une",
    "mon",
    "utilisant",
    "ein",
    "eine",
    "weiterer",
    "weitere",
    "mein",
    "meine",
    "otro",
    "sitio",
    "realizado",
    "con",
    "más",
    "de",
    "mi",
    "altro",
    "nuovo",
    "sito",
    "targato",
    "solo",
    "il",
    "mio",
    "zomaar",
    "een",
    "andere",
    "nog",
    "mijn",
    "só",
    "mais",
    "um",
    "apenas",
    "meu",
    "ännu",
    "en",
    "webbplats",
    "blogg",
    "endnu",
    "et",
    "websted",
    "nok",
    "nettsted",
    "kolejna",
    "witryna",
    "oparta",
    "na",
];

/// Hosting control panels whose default page names the panel, often with its
/// version ("Panel Edition 18.0.1").
const CONTROL_PANELS: &[&str] = &[
    "plesk",
    "cpanel",
    "directadmin",
    "webmin",
    "virtualmin",
    "ispconfig",
    "cyberpanel",
    "hestiacp",
    "aapanel",
];

/// Words of image alt text and page controls ("slideshow right arrow",
/// "scroll to top") that a page can expose where a site name belongs. A name
/// made only of these words, at least one of them a control word, is page
/// furniture.
const PAGE_CONTROL_WORDS: &[&str] = &[
    "arrow",
    "arrows",
    "chevron",
    "icon",
    "icons",
    "svg",
    "png",
    "img",
    "shape",
    "scroll",
    "reset",
    "slideshow",
    "slider",
    "skip",
    "toggle",
    "cookie",
    "cookies",
    "button",
    "thumbnail",
    "spinner",
];

const PAGE_FURNITURE_WORDS: &[&str] = &[
    "right",
    "left",
    "up",
    "down",
    "to",
    "top",
    "bottom",
    "back",
    "next",
    "previous",
    "prev",
    "close",
    "open",
    "menu",
    "toggle",
    "search",
    "play",
    "pause",
    "box",
    "comment",
    "comments",
    "cloud",
    "clouds",
    "image",
    "logo",
    "banner",
    "content",
    "main",
    "navigation",
    "consent",
    "settings",
    "preferences",
    "policy",
    "notice",
];

const CALL_TO_ACTION_PREFIXES: &[&[&str]] = &[
    &["follow", "us"],
    &["like", "us"],
    &["find", "us"],
    &["join", "us"],
    &["visit", "us"],
    &["connect", "with", "us"],
];

const SOCIAL_NETWORKS: &[&str] = &[
    "linkedin",
    "facebook",
    "instagram",
    "twitter",
    "youtube",
    "tiktok",
    "pinterest",
    "threads",
];

/// Spam on hijacked domains advertises casinos outside the UK gambling
/// self-exclusion scheme ("non gamstop casinos", "sites not on gamstop"),
/// compared with spacing and punctuation removed.
const GAMBLING_SPAM_PHRASES: &[&str] = &[
    "nongamstop",
    "notongamstop",
    "withoutgamstop",
    "outsidegamstop",
];

/// A hosting provider's placeholder page names the provider after the word
/// ("Placeholder - Provider").
const HOSTING_PLACEHOLDER_PREFIXES: &[&str] = &["placeholder - ", "placeholder | "];

/// `text` names something other than the company at `domain`, unless the
/// domain carries it: a placeholder, WordPress's default, a platform or
/// registrar, a control panel's default page, page furniture or a call to
/// action. A site on a platform's subdomain (`tenant.platform.example`)
/// carries the platform's name without being the platform. A platform's name
/// stays when `url`, the page a redirect from `domain` ended on, is the
/// platform's own home page: the domain is the platform's.
pub(super) fn names_something_else(text: &str, domain: &str, url: &str) -> bool {
    let label = label_key(text);
    let words = label_words(&label);

    let compact = compact_alnum(text);
    let compact_without_suffix = psl::domain_str(&label)
        .filter(|registrable| *registrable == label)
        .and_then(|registrable| registrable.split('.').next())
        .map(compact_alnum);
    let names_one_of = |names: &[&str]| {
        names.iter().any(|name| {
            let name = compact_alnum(name);
            name == compact || compact_without_suffix.as_ref() == Some(&name)
        })
    };
    let names_a_platform = names_one_of(PLATFORM_NAMES);
    let names_a_host = names_a_platform || names_one_of(DOMAIN_SELLERS);
    let not_a_name = names_a_host
        || PLACEHOLDER_NAMES.contains(&label.as_str())
        || is_wordpress_default(&words)
        || is_control_panel_page(&words)
        || is_page_furniture(&words)
        || is_call_to_action(&words);

    not_a_name
        && (domain_match_tier(text, &domain_stem(domain)) == 0
            || (names_a_host && is_subdomain(domain)))
        && !(names_a_platform && is_platform_home(text, domain, url))
}

pub(super) fn is_gambling_spam(text: &str) -> bool {
    let compact = compact_alnum(text);
    GAMBLING_SPAM_PHRASES
        .iter()
        .any(|phrase| compact.contains(phrase))
}

pub(super) fn is_hosting_placeholder_page(text: &str, stem: &str) -> bool {
    let lower = text.trim().to_lowercase();
    HOSTING_PLACEHOLDER_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        && domain_match_tier("placeholder", stem) == 0
}

/// `text` without a phrase of two or more words said twice ("Acme Labs Acme
/// Labs", optionally followed by a boilerplate label such as "Home"). When the
/// doubled phrase is what matches the domain, only the label goes. A single
/// doubled word such as a place name stays.
pub(super) fn collapse_repeated_phrase(text: &str, stem: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    (2..=words.len() / 2).find_map(|length| {
        let (first, rest) = words.split_at_checked(length)?;
        let (second, tail) = rest.split_at_checked(length)?;
        let repeated = first
            .iter()
            .zip(second)
            .all(|(left, right)| left.to_lowercase() == right.to_lowercase());
        let tail = tail.join(" ");
        if !repeated || !(tail.is_empty() || is_boilerplate_label(&tail)) {
            return None;
        }

        let phrase = first.join(" ");
        let doubled = words.get(..length * 2)?.join(" ");
        if domain_match_tier(&phrase, stem) >= domain_match_tier(&doubled, stem) {
            Some(phrase)
        } else {
            Some(doubled)
        }
    })
}

/// Whether `url` is the home page of the platform `text` spells: the root of
/// the platform's own registrable domain at its apex or `www`, with `domain`
/// neither one of its subdomains nor a site under a hosting suffix
/// (`tenant.platformsites.example`). A profile on the platform
/// (`/company/acme`, `/acme`), a site it hosts, or a forward whose query names
/// `domain` (a lapsed domain's) is not.
fn is_platform_home(text: &str, domain: &str, url: &str) -> bool {
    let Some((host, path)) = host_and_path(url) else {
        return false;
    };
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let domain = domain.trim().trim_matches('.').to_lowercase();
    let query = url.split_once('?').map(|(_, query)| query.to_lowercase());
    psl::domain_str(host) == Some(host)
        && path.trim_matches('/').is_empty()
        && query.is_none_or(|query| !query.contains(domain.strip_prefix("www.").unwrap_or(&domain)))
        && !domain.ends_with(&format!(".{host}"))
        && psl::suffix(domain.as_bytes())
            .is_none_or(|suffix| suffix.typ() != Some(psl::Type::Private))
        && domain_match_tier(text, &domain_stem(host)) >= 3
}

fn host_and_path(url: &str) -> Option<(String, &str)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host).trim_end_matches('.');
    (!host.is_empty()).then(|| (host.to_lowercase(), path))
}

/// A name made only of the words WordPress puts in a new site's name or
/// tagline, "WordPress" among them.
fn is_wordpress_default(words: &[&str]) -> bool {
    let is_wordpress = |word: &&str| matches!(*word, "wordpress" | "wordpressie");
    words.iter().any(is_wordpress)
        && words
            .iter()
            .all(|word| is_wordpress(word) || WORDPRESS_DEFAULT_WORDS.contains(word))
}

pub(super) fn is_subdomain(domain: &str) -> bool {
    let host = domain.trim().trim_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    psl::domain_str(host).is_some_and(|registrable| registrable != host)
}

/// The whole text is a call to action: "Follow us", "Connect with us on
/// LinkedIn", "Watch us on YouTube".
fn is_call_to_action(words: &[&str]) -> bool {
    let on_network = |rest: &[&str]| matches!(rest, [on, network] if *on == "on" && SOCIAL_NETWORKS.contains(network));

    matches!(words, [_, us, rest @ ..] if *us == "us" && on_network(rest))
        || CALL_TO_ACTION_PREFIXES.iter().any(|prefix| {
            words
                .strip_prefix(*prefix)
                .is_some_and(|rest| rest.is_empty() || on_network(rest))
        })
}

fn label_words(label: &str) -> Vec<&str> {
    label
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '_' | '-'))
        .filter(|word| !word.is_empty())
        .collect()
}

fn is_control_panel_page(words: &[&str]) -> bool {
    let Some((first, rest)) = words.split_first() else {
        return false;
    };
    CONTROL_PANELS.contains(first)
        && rest.last().is_none_or(|last| {
            let version = last.strip_prefix('v').unwrap_or(last);
            !version.is_empty() && version.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
        })
}

fn is_page_furniture(words: &[&str]) -> bool {
    let single_cookie_plugin =
        matches!(words, [word] if word.len() > "cookie".len() && word.starts_with("cookie"));
    single_cookie_plugin
        || words == ["back", "to", "top"]
        || (words.iter().any(|word| PAGE_CONTROL_WORDS.contains(word))
            && words.iter().all(|word| {
                PAGE_CONTROL_WORDS.contains(word) || PAGE_FURNITURE_WORDS.contains(word)
            }))
}
