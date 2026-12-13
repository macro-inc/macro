//! Site-name text that names something other than the company: a
//! placeholder, a platform or registrar, a hosting default page, page
//! furniture, a call to action or spam, and a name said twice.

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

/// Platforms whose own name a site they host can carry, and registrars and
/// domain marketplaces whose name a parked or for-sale domain shows. Compared
/// as the whole name with punctuation and spacing ignored, with or without the
/// platform's domain suffix ("Platform.com").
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
/// domain carries it: a placeholder, a platform or registrar, a control panel's
/// default page, page furniture or a call to action. A site on a platform's
/// subdomain (`tenant.platform.example`) carries the platform's name without
/// being the platform.
pub(super) fn names_something_else(text: &str, domain: &str) -> bool {
    let label = label_key(text);
    let words = label_words(&label);

    let compact = compact_alnum(text);
    let compact_without_suffix = psl::domain_str(&label)
        .filter(|registrable| *registrable == label)
        .and_then(|registrable| registrable.split('.').next())
        .map(compact_alnum);
    let names_a_platform = PLATFORM_NAMES.iter().any(|platform| {
        let platform = compact_alnum(platform);
        platform == compact || compact_without_suffix.as_ref() == Some(&platform)
    });
    let not_a_name = names_a_platform
        || PLACEHOLDER_NAMES.contains(&label.as_str())
        || is_control_panel_page(&words)
        || is_page_furniture(&words)
        || is_call_to_action(&words);

    not_a_name
        && (domain_match_tier(text, &domain_stem(domain)) == 0
            || (names_a_platform && is_subdomain(domain)))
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
