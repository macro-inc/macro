//! Site-name text that names something other than the company: a
//! placeholder, a menu or navigation word, WordPress's default name or
//! tagline, a platform, web host or registrar, a hosting default page, a bot
//! check or block page, page furniture, a call to action or spam, and a name
//! said twice. A maintenance notice, a sign-in page, a social network page or
//! an image caption that carries the company's name is cut down to it.

use std::borrow::Cow;

use super::{
    EDGE_SEPARATORS, compact_alnum, domain_match_tier, domain_stem, is_boilerplate_label,
    label_key, trim_separators,
};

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
    "test",
    "test site",
    "test page",
    "mywebsite",
];

/// Whole names that are a menu, navigation or page control label rather than
/// a name ("Search", "Menu", "Filter options"), in English and the languages
/// sites most often show them in. They stand unless the domain carries the
/// word, like [`PLACEHOLDER_NAMES`].
const NAVIGATION_NAMES: &[&str] = &[
    "search",
    "search results",
    "site search",
    "menu",
    "main menu",
    "navigation",
    "main navigation",
    "calendar",
    "next",
    "previous",
    "close",
    "filter",
    "filters",
    "filter options",
    "sort by",
    "reviews",
    "support",
    "overview",
    "links",
    "profile",
    "cart",
    "shopping cart",
    "basket",
    "checkout",
    "my account",
    "account",
    "report abuse",
    "main website",
    "please wait",
    "loader",
    "sitemap",
    "site map",
    "inizio",
    "sākumlapa",
    "úvod",
    "főoldal",
    "kezdőlap",
    "domov",
    "početna",
    "naslovna",
    "aktuelles",
    "suche",
    "buscar",
    "recherche",
    "cerca",
    "zoeken",
    "sök",
    "haku",
    "menü",
    "menú",
];

/// Whole names of a maintenance or launch notice with no company named in it.
/// A notice that names the company is cut down to the name
/// ([`cut_to_company_name`]).
const NOTICE_NAMES: &[&str] = &[
    "maintenance mode",
    "under maintenance",
    "site under maintenance",
    "website under maintenance",
    "down for maintenance",
    "scheduled maintenance",
    "page under construction",
    "website under construction",
];

/// Whole names of a page that blocks or challenges the visitor instead of
/// showing the site, and the services that serve such pages, whose name opens
/// the page's ("Radware Page").
const BLOCK_PAGE_NAMES: &[&str] = &[
    "forbidden",
    "access restricted",
    "request blocked",
    "request rejected",
    "security check",
];

const BOT_CHECK_SERVICES: &[&str] = &[
    "Cloudflare",
    "DataDome",
    "DDoS-Guard",
    "Imperva",
    "Incapsula",
    "PerimeterX",
    "Radware",
    "Sucuri",
];

/// Phrases of a bot check ("Checking your browser", "Client Challenge"),
/// anywhere in the name.
const BOT_CHECK_PHRASES: &[&[&str]] = &[
    &["client", "challenge"],
    &["checking", "your", "browser"],
    &["checking", "the", "browser"],
    &["verify", "you", "are", "human"],
    &["verifying", "you", "are", "human"],
    &["are", "you", "a", "robot"],
    &["are", "you", "human"],
    &["human", "verification"],
    &["bot", "check"],
    &["bot", "protection"],
    &["bot", "verification"],
    &["bot", "detection"],
    &["ddos", "protection"],
    &["unusual", "traffic"],
    &["pardon", "our", "interruption"],
    &["website", "firewall"],
    &["web", "application", "firewall"],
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

/// Web hosts and registrars whose name a site they host shows on a default,
/// placeholder or parked page ("Hosted By One.com" is caught by its wording).
const WEB_HOSTS: &[&str] = &[
    "1st Domains",
    "Bluehost",
    "DreamHost",
    "Gandi",
    "HostGator",
    "Hostinger",
    "Hetzner",
    "IONOS",
    "One.com",
    "OVH",
    "OVHcloud",
    "Register.com",
    "SiteGround",
    "Strato",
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

/// Social networks whose name on a page is a link or button to the company's
/// page there ("Acme Facebook page", "WhatsApp"). Networks named with an
/// everyday word ("Threads", "Telegram") are left out: a company can carry
/// the word in its own name.
const SOCIAL_PAGE_NETWORKS: &[&str] = &[
    "linkedin",
    "facebook",
    "instagram",
    "twitter",
    "youtube",
    "tiktok",
    "pinterest",
    "whatsapp",
    "snapchat",
];

/// Words around a social network's name on a link or button to it ("Visit
/// our Facebook page", "Consulter la chaîne YouTube").
const SOCIAL_FILLER_WORDS: &[&str] = &[
    "page",
    "pagina",
    "seite",
    "profile",
    "profil",
    "channel",
    "chaîne",
    "consulter",
    "visit",
    "follow",
    "like",
    "us",
    "on",
    "our",
    "the",
    "la",
    "le",
    "de",
    "official",
    "account",
    "search",
    "formerly",
    "icon",
    "button",
    "share",
    "link",
];

/// Words that open or close a sign-in or social link around the company's name
/// ("Follow Acme on Instagram", "Sign in to your Acme account").
const LEADING_CALL_TO_ACTION_WORDS: &[&str] = &["follow", "visit", "like", "find", "join"];
const TRAILING_CALL_TO_ACTION_WORDS: &[&str] = &["account", "page", "portal", "profile", "area"];

/// Words of a sign-in page's title ("Webmail", "Staff Login", "Sign in to …").
const SIGN_IN_WORDS: &[&str] = &["login", "logon", "signin", "sign-in", "log-in", "webmail"];

const SIGN_IN_PAIRS: &[[&str; 2]] = &[["log", "in"], ["sign", "in"], ["log", "on"]];

const SIGN_IN_FILLER_WORDS: &[&str] = &[
    "to",
    "your",
    "the",
    "account",
    "staff",
    "member",
    "members",
    "client",
    "clients",
    "customer",
    "customers",
    "user",
    "users",
    "admin",
    "employee",
    "partner",
    "student",
    "portal",
    "page",
    "app",
    "area",
    "secure",
    "roundcube",
    "zimbra",
    "owa",
    "here",
];

/// A maintenance or launch notice that ends the text after the company's name
/// ("Acme is under maintenance", "Acme website coming soon").
const NOTICE_MARKERS: &[&str] = &[
    "under maintenance",
    "under construction",
    "maintenance mode",
    "down for maintenance",
    "coming soon",
    "launching soon",
];

/// A host's note after the company's name ("Acme hosted by Examplehost"),
/// followed by the host's name or address.
const HOST_NOTE_MARKERS: &[&str] = &["hosted by", "hosted on"];

/// Words a lottery or slot spam word follows inside one word ("slotgacor",
/// "bandartogel"); other words ending in one are left alone.
const GAMBLING_SPAM_PREFIXES: &[&str] = &[
    "slot", "bandar", "situs", "agen", "judi", "link", "live", "toto",
];

/// Words of a notice that come between the company's name and the notice.
const NOTICE_FILLER_WORDS: &[&str] = &[
    "is",
    "are",
    "currently",
    "temporarily",
    "now",
    "website",
    "site",
    "page",
    "new",
    "our",
    "my",
    "the",
    "will",
    "be",
];

/// The last word of an image caption ("Acme logo").
const CAPTION_WORDS: &[&str] = &["logo", "logotype", "logotipo"];

/// Spam on hijacked domains advertises casinos outside a national gambling
/// self-exclusion scheme ("non gamstop casinos", "sites not on gamstop",
/// "casino ohne OASIS", "casino zonder CRUKS", "casino utan spelpaus"),
/// compared with spacing and punctuation removed.
const GAMBLING_SPAM_PHRASES: &[&str] = &[
    "nongamstop",
    "notongamstop",
    "withoutgamstop",
    "outsidegamstop",
    "ohneoasis",
    "zondercruks",
    "spelpaus",
    "utansvensklicens",
    "udenrofus",
];

/// Gambling words that are also ordinary words in real names ("Resort &
/// Casino", "Slot Cars", "Jackpot Food Mart"): spam only beside another of
/// them, a word of [`GAMBLING_SPAM_CONTEXT_WORDS`] or a recent year ("Online
/// Casinos", "Betting Sites", "Casino Reviews", "Casinos Australia 2026"), or
/// numbered ("slot88").
const GAMBLING_WORDS: &[&str] = &[
    "casino",
    "casinos",
    "slot",
    "slots",
    "betting",
    "poker",
    "jackpot",
    "jackpots",
    "roulette",
    "sportsbook",
    "sportsbooks",
    "bookmaker",
    "bookmakers",
];

const GAMBLING_SPAM_CONTEXT_WORDS: &[&str] = &[
    "online",
    "bonus",
    "bonuses",
    "sites",
    "situs",
    "daftar",
    "terpercaya",
    "resmi",
    "deposit",
    "spins",
    "terbaik",
    "review",
    "reviews",
    "guide",
    "ranking",
    "rating",
    "ratings",
    "verification",
    "crypto",
    "bitcoin",
    "without",
    "utan",
    "ohne",
    "zonder",
    "uden",
    "com",
    "net",
    "canada",
    "australia",
    "uk",
    "nz",
    "usa",
    "ireland",
    "india",
    "schweiz",
    "deutschland",
    "österreich",
    "sverige",
    "suomi",
    "norge",
    "danmark",
    "nederland",
];

/// Gambling spam brands, spam on their own. Words that are also a first name,
/// a place or a brand ("Judi", "Bandar", "Toto") count only in
/// [`GAMBLING_PHRASES`].
const GAMBLING_BRANDS: &[&str] = &["sbobet", "maxwin", "1xbet", "mostbet", "vavada"];

const GAMBLING_PHRASES: &[[&str; 2]] = &[
    ["judi", "online"],
    ["judi", "bola"],
    ["agen", "judi"],
    ["situs", "judi"],
    ["situs", "toto"],
    ["toto", "macau"],
    ["bandar", "bola"],
];

/// A hosting provider's placeholder page names the provider after the word
/// ("Placeholder - Provider").
const HOSTING_PLACEHOLDER_PREFIXES: &[&str] = &["placeholder - ", "placeholder | "];

/// `text` names something other than the company at `domain`, unless the
/// domain carries it: a placeholder, a menu or navigation word, a notice with
/// no company in it, WordPress's default, a platform, web host or registrar,
/// a host's placeholder, a bot check or block page, a control panel's default
/// page, page furniture, a call to action or gambling spam. A site on a
/// platform's subdomain (`tenant.platform.example`) carries the platform's
/// name without being the platform. A platform's name stays when `url`, the
/// page a redirect from `domain` ended on, is the platform's own home page:
/// the domain is the platform's.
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
    let names_a_host = names_a_platform || names_one_of(DOMAIN_SELLERS) || names_one_of(WEB_HOSTS);
    let not_a_name = names_a_host
        || PLACEHOLDER_NAMES.contains(&label.as_str())
        || NAVIGATION_NAMES.contains(&label.as_str())
        || NOTICE_NAMES.contains(&label.as_str())
        || BLOCK_PAGE_NAMES.contains(&label.as_str())
        || names_one_of(BOT_CHECK_SERVICES)
        || words.first().is_some_and(|first| {
            BOT_CHECK_SERVICES
                .iter()
                .any(|service| compact_alnum(service) == compact_alnum(first))
        })
        || is_bot_check(&words)
        || is_host_placeholder(&label, &words)
        || is_wordpress_default(&words)
        || is_control_panel_page(&words)
        || is_page_furniture(&words)
        || is_call_to_action(&words)
        || is_social_icon(&words)
        || has_gambling_word(text);

    not_a_name
        && (domain_match_tier(text, &domain_stem(domain)) == 0
            || (names_a_host && is_subdomain(domain)))
        && !(names_a_platform && is_platform_home(text, domain, url))
}

/// Gambling spam: casinos outside the self-exclusion scheme, wherever the page
/// is, or gambling spam words on a page none of whose parts matches the
/// domain.
pub(super) fn is_gambling_spam(text: &str, stem: &str) -> bool {
    let compact = compact_alnum(text);
    GAMBLING_SPAM_PHRASES
        .iter()
        .any(|phrase| compact.contains(phrase))
        || (has_gambling_word(text)
            && domain_match_tier(text, stem) == 0
            && text
                .split(|ch: char| EDGE_SEPARATORS.contains(&ch))
                .all(|part| domain_match_tier(part, stem) == 0))
}

/// Gambling spam words: a brand of [`GAMBLING_BRANDS`], a phrase of
/// [`GAMBLING_PHRASES`], a numbered gambling word ("slot88", "bet365"), a
/// lottery or slot spam word alone or joined to a spam word ("togel",
/// "slotgacor"), a "…toto" lottery brand, or a word of [`GAMBLING_WORDS`]
/// right beside another or beside a spam word or a recent year. A word set
/// apart by punctuation ("Poker & Casino", "Casino, Online …") is not beside
/// it.
fn has_gambling_word(text: &str) -> bool {
    let words: Vec<String> = text
        .split_whitespace()
        .flat_map(|token| {
            let mut parts: Vec<String> = token
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_lowercase)
                .collect();
            if parts.is_empty() || token.ends_with([',', ';']) {
                parts.push(String::new());
            }
            parts
        })
        .collect();
    let spam_word = words.iter().any(|word| {
        let bare = word.trim_end_matches(|ch: char| ch.is_ascii_digit());
        let numbered = !bare.is_empty() && bare.len() < word.len();
        GAMBLING_BRANDS.contains(&bare)
            || (numbered && (GAMBLING_WORDS.contains(&bare) || bare == "bet"))
            || ["togel", "gacor"].iter().any(|spam| {
                bare.starts_with(spam)
                    || bare
                        .strip_suffix(spam)
                        .is_some_and(|prefix| GAMBLING_SPAM_PREFIXES.contains(&prefix))
            })
            || (bare.len() > "toto".len() + 2 && bare.ends_with("toto"))
    });
    let phrase = words.windows(2).any(|pair| {
        GAMBLING_PHRASES
            .iter()
            .any(|[first, second]| pair[0] == *first && pair[1] == *second)
    });
    let spam_beside = |word: &str, neighbour: &str| {
        GAMBLING_SPAM_CONTEXT_WORDS.contains(&neighbour)
            || (GAMBLING_WORDS.contains(&neighbour) && neighbour != word)
            || neighbour
                .parse::<u16>()
                .is_ok_and(|year| (2020..2040).contains(&year))
    };
    let in_spam_context = words.iter().enumerate().any(|(index, word)| {
        GAMBLING_WORDS.contains(&word.as_str())
            && [index.checked_sub(1), Some(index + 1)]
                .into_iter()
                .flatten()
                .filter_map(|neighbour| words.get(neighbour))
                .any(|neighbour| spam_beside(word, neighbour))
    });
    spam_word || phrase || in_spam_context
}

/// What is left of `text` once a maintenance notice, a host's note, a sign-in
/// page, a social network page or an image caption around the company's name
/// is cut away: "Acme is under maintenance", "Acme hosted by Examplehost",
/// "Acme Facebook page" and "Acme logo" become "Acme", and "Staff Login"
/// becomes nothing. A notice or host's note names the site itself, so its
/// name stays; on the other pages the name left must match the domain, since
/// a sign-in page, a social link or a logo can be another company's. `None`
/// when nothing that names the company is left. Text that is none of these
/// comes back whole, and so does text whose cut words the domain carries
/// ("Northwind Logo" on a domain named "northwind logos", a network's own
/// page): there the word is part of the name.
pub(super) fn cut_to_company_name<'a>(text: &'a str, domain: &str) -> Option<Cow<'a, str>> {
    let stem = domain_stem(domain);
    if domain_match_tier(text, &stem) >= 3 {
        return Some(Cow::Borrowed(text));
    }
    let (cut, marked, must_match_domain) = if let Some((name, marker)) = cut_notice(text) {
        (name.map(Cow::Borrowed), vec![compact_alnum(marker)], false)
    } else if let Some((name, marked)) = cut_words(text, &stem) {
        (name.map(Cow::Owned), marked, true)
    } else if let Some((name, caption)) = cut_caption(text) {
        (name.map(Cow::Borrowed), vec![caption], true)
    } else {
        return Some(Cow::Borrowed(text));
    };
    if marked
        .iter()
        .any(|word| word.len() >= 3 && stem.contains(word.as_str()))
    {
        return Some(Cow::Borrowed(text));
    }
    cut.filter(|name| !must_match_domain || domain_match_tier(name, &stem) > 0)
}

/// `Some` when `text` ends in a notice or a host's note that follows the
/// company's name, with the name (or `None` when no name comes before it) and
/// the notice's marker. A notice that opens the text ("Under Construction -
/// Acme") is left to the separator split, and text that goes on after a
/// notice ("Always Under Construction LLC") is not one.
fn cut_notice(text: &str) -> Option<(Option<&str>, &'static str)> {
    let lower = text.to_ascii_lowercase();
    let start_of = |markers: &'static [&'static str], ends: &dyn Fn(&str) -> bool| {
        markers
            .iter()
            .filter_map(|marker| {
                lower
                    .match_indices(marker)
                    .map(|(start, _)| (start, *marker))
                    .find(|(start, _)| {
                        let after = lower.get(start + marker.len()..).unwrap_or_default();
                        lower
                            .get(..*start)
                            .and_then(|before| before.chars().next_back())
                            .is_some_and(|ch| !ch.is_alphanumeric())
                            && !after.starts_with(char::is_alphanumeric)
                            && ends(after.trim_matches(|ch: char| !ch.is_alphanumeric()))
                    })
            })
            .min()
    };
    let notice = start_of(NOTICE_MARKERS, &str::is_empty);
    let host_note = start_of(HOST_NOTE_MARKERS, &|host: &str| {
        looks_like_a_domain(host) || (!host.is_empty() && host.split_whitespace().count() <= 2)
    });
    let (start, marker) = notice.into_iter().chain(host_note).min()?;
    let mut name = text.get(..start)?;
    loop {
        name = trim_name_edges(name);
        let Some((rest, last)) = name.rsplit_once(char::is_whitespace) else {
            if NOTICE_FILLER_WORDS.contains(&name.to_lowercase().as_str()) {
                name = "";
            }
            break;
        };
        if !NOTICE_FILLER_WORDS.contains(&last.to_lowercase().as_str()) {
            break;
        }
        name = rest;
    }
    Some(((!name.is_empty()).then_some(name), marker))
}

/// `Some` when `text` carries a sign-in word or a social network's name, with
/// what is left once those words go together with the filler words and loose
/// punctuation right next to them ("Staff Login", "Visit our Facebook page")
/// and a call to action left at either end ("Follow Acme on Instagram", "Sign
/// in to your Acme account"), or `None` when nothing is, and the words
/// marked. A filler word of four letters or more that `stem` carries is part
/// of the name ("Northwind Portal Login" on a "northwind portal" domain).
fn cut_words(text: &str, stem: &str) -> Option<(Option<String>, Vec<String>)> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let words: Vec<String> = tokens
        .iter()
        .map(|token| {
            token
                .trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_lowercase()
        })
        .collect();
    let mut cut = vec![false; tokens.len()];
    let mut marked = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let covered = sign_in_words_at(&words, index).max(social_network_at(&words, index));
        if covered > 0 {
            cut.iter_mut()
                .skip(index)
                .take(covered)
                .for_each(|flag| *flag = true);
            marked.push(compact_alnum(&words[index..index + covered].concat()));
        }
        index += covered.max(1);
    }
    if marked.is_empty() {
        return None;
    }
    let in_the_name = |word: &str| word.len() >= 4 && stem.contains(word);
    let filler = |word: &str| {
        word.is_empty()
            || ((SIGN_IN_FILLER_WORDS.contains(&word) || SOCIAL_FILLER_WORDS.contains(&word))
                && !in_the_name(word))
    };
    while let Some(index) = (0..words.len()).find(|index| {
        let next_to_cut = index.checked_sub(1).is_some_and(|before| cut[before])
            || cut.get(index + 1).is_some_and(|after| *after);
        !cut[*index] && next_to_cut && filler(&words[*index])
    }) {
        cut[index] = true;
    }
    let mut kept: Vec<(&str, &str)> = tokens
        .iter()
        .zip(&words)
        .zip(&cut)
        .filter(|(_, cut)| !**cut)
        .map(|((token, word), _)| (*token, word.as_str()))
        .collect();
    let call_to_action = |words: &[&str], word: &str| words.contains(&word) && !in_the_name(word);
    while kept
        .first()
        .is_some_and(|(_, word)| call_to_action(LEADING_CALL_TO_ACTION_WORDS, word))
    {
        kept.remove(0);
    }
    while kept
        .last()
        .is_some_and(|(_, word)| call_to_action(TRAILING_CALL_TO_ACTION_WORDS, word))
    {
        kept.pop();
    }
    let only_filler = kept.iter().all(|(_, word)| {
        word.is_empty() || SIGN_IN_FILLER_WORDS.contains(word) || SOCIAL_FILLER_WORDS.contains(word)
    });
    if only_filler {
        return Some((None, marked));
    }
    let joined = kept
        .iter()
        .map(|(token, _)| *token)
        .collect::<Vec<_>>()
        .join(" ");
    let name = trim_name_edges(&joined);
    Some(((!name.is_empty()).then(|| name.to_string()), marked))
}

fn sign_in_words_at(words: &[String], index: usize) -> usize {
    let Some(word) = words.get(index) else {
        return 0;
    };
    if SIGN_IN_WORDS.contains(&word.as_str()) {
        return 1;
    }
    let next = words.get(index + 1);
    if SIGN_IN_PAIRS
        .iter()
        .any(|[first, second]| word == first && next.is_some_and(|next| next == second))
    {
        return 2;
    }
    0
}

fn social_network_at(words: &[String], index: usize) -> usize {
    words
        .get(index)
        .is_some_and(|word| SOCIAL_PAGE_NETWORKS.contains(&word.as_str()))
        .into()
}

/// `Some` when `text` ends in a caption word ("logo"), with what comes before
/// it (or `None` when nothing does) and the caption word.
fn cut_caption(text: &str) -> Option<(Option<&str>, String)> {
    let trimmed = text.trim_end();
    let (before, last) = trimmed
        .rsplit_once(|ch: char| ch.is_whitespace() || matches!(ch, '-' | '_'))
        .unwrap_or(("", trimmed));
    let caption = compact_alnum(last);
    if !CAPTION_WORDS.contains(&caption.as_str()) {
        return None;
    }
    let name = trim_name_edges(before.trim_end_matches('_'));
    Some(((!name.is_empty()).then_some(name), caption))
}

/// `text` is a domain name ("one.com", "examplehost.example"), not an
/// abbreviation followed by words ("St. Mary Parish").
fn looks_like_a_domain(text: &str) -> bool {
    let labels: Vec<&str> = text.split('.').collect();
    labels.len() > 1
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|ch| ch.is_alphanumeric() || ch == '-')
        })
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.chars().all(char::is_alphabetic))
}

/// `text` without separators at either end and without a bracket a cut left
/// open ("Acme (" from "Acme (coming soon)").
fn trim_name_edges(text: &str) -> &str {
    let mut text = text;
    loop {
        let trimmed = trim_separators(text)
            .trim_end_matches(['(', '[', '{'])
            .trim_start_matches([')', ']', '}']);
        if trimmed.len() == text.len() {
            return trimmed;
        }
        text = trimmed;
    }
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

/// A bot check: a captcha ("reCAPTCHA", "Radware Captcha Page") or one of
/// [`BOT_CHECK_PHRASES`] anywhere in the name.
fn is_bot_check(words: &[&str]) -> bool {
    words.iter().any(|word| word.contains("captcha"))
        || BOT_CHECK_PHRASES
            .iter()
            .any(|phrase| words.windows(phrase.len()).any(|window| window == *phrase))
}

/// A social network's icon named after its icon font ("facebook-f icon",
/// "linkedin-in icon").
fn is_social_icon(words: &[&str]) -> bool {
    words.last() == Some(&"icon") && words.iter().any(|word| SOCIAL_PAGE_NETWORKS.contains(word))
}

/// A web host's or site builder's placeholder: "Hosted by" a host's name or
/// address, "… Website Template".
fn is_host_placeholder(label: &str, words: &[&str]) -> bool {
    let hosted_by_a_host = match words {
        ["hosted", "by" | "with" | "on", _, ..] => {
            let host = label
                .split_whitespace()
                .skip(2)
                .collect::<Vec<_>>()
                .join(" ");
            looks_like_a_domain(&host)
                || [WEB_HOSTS, DOMAIN_SELLERS, PLATFORM_NAMES]
                    .iter()
                    .any(|names| {
                        names
                            .iter()
                            .any(|name| compact_alnum(name) == compact_alnum(&host))
                    })
        }
        _ => false,
    };
    hosted_by_a_host || matches!(words, [.., "website" | "site", "template"])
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
