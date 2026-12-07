//! How an overlaid app (or GitHub) is shown when the connector service
//! doesn't list it: a curated display name, else one read from its slug, and
//! its server's site favicon.

use connectors_core::discovery::CatalogApp;
use connectors_core::models::ConnectorId;
use url::Url;

#[cfg(test)]
mod test;

/// Display names whose casing or wording the slug can't give.
const DISPLAY_NAMES: &[(&str, &str)] = &[
    ("ai_ml_api", "AI/ML API"),
    ("airtable_oauth", "Airtable"),
    ("anydb", "AnyDB"),
    ("apex_27", "Apex27"),
    ("apollo_io", "Apollo"),
    ("are_na", "Are.na"),
    ("cal_com", "Cal.com"),
    ("calendly_v2", "Calendly"),
    ("clevertap", "CleverTap"),
    ("coinmarketcap", "CoinMarketCap"),
    ("convertkit", "Kit"),
    ("customer_io", "Customer.io"),
    ("dataforseo", "DataForSEO"),
    ("deepl", "DeepL"),
    ("digital_ocean", "DigitalOcean"),
    ("docsbot_ai", "DocsBot AI"),
    ("esputnik", "eSputnik"),
    ("ezeep_blue", "ezeep Blue"),
    ("f15five", "15Five"),
    ("fal_ai", "fal.ai"),
    ("fly_io", "Fly.io"),
    ("getresponse", "GetResponse"),
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("https_airbyte_com", "Airbyte"),
    ("iauditor_by_safetyculture", "SafetyCulture"),
    ("ilovepdf", "iLovePDF"),
    ("ipinfo_io", "IPinfo"),
    ("lagrowthmachine", "La Growth Machine"),
    ("launchnotes", "LaunchNotes"),
    ("logo_dev", "Logo.dev"),
    ("loops_so", "Loops"),
    ("mailerlite", "MailerLite"),
    ("mailersend", "MailerSend"),
    ("meetgeek", "MeetGeek"),
    ("monday", "monday.com"),
    ("mongodb", "MongoDB"),
    ("mx_toolbox", "MxToolbox"),
    ("neon_postgres", "Neon Postgres"),
    ("onlyoffice_docspace", "ONLYOFFICE DocSpace"),
    ("openphone", "OpenPhone"),
    ("openrouter", "OpenRouter"),
    ("pandadoc", "PandaDoc"),
    ("paypal", "PayPal"),
    ("pdf4me", "PDF4me"),
    ("posthog", "PostHog"),
    ("productive_io", "Productive"),
    ("roamresearch", "Roam Research"),
    ("rocketreach", "RocketReach"),
    ("screenshotone", "ScreenshotOne"),
    ("sendpulse", "SendPulse"),
    ("similarweb_digitalrank_api", "Similarweb"),
    ("textmagic", "TextMagic"),
    ("ticktick", "TickTick"),
    ("time_tracker_by_ebillity", "Time Tracker by eBillity"),
    ("uptimerobot", "UptimeRobot"),
    ("wordpress_com", "WordPress.com"),
];

/// Slug endings that name how an app authenticates, not the app.
const AUTH_SUFFIXES: &[&str] = &[
    "_api_keys",
    "_api_key",
    "_custom_app",
    "_management_api",
    "_metadata_api",
    "_oauth",
    "_service_account",
    "_session_auth",
    "_token_auth",
    "_v2",
];

/// The entry for `app`, overlaid at `server` (empty for GitHub, whose logo
/// the web app bundles).
pub(super) fn overlay_entry(app: &ConnectorId, server: &str) -> CatalogApp {
    CatalogApp {
        id: app.clone(),
        name: display_name(app.as_str()),
        description: None,
        icon_url: favicon(server),
        categories: Vec::new(),
    }
}

/// The curated name, else the slug without its auth ending, each word
/// capitalized (`bright_data` → `Bright Data`).
pub(super) fn display_name(slug: &str) -> String {
    if let Some((_, name)) = DISPLAY_NAMES.iter().find(|(known, _)| *known == slug) {
        return (*name).to_owned();
    }
    let base = AUTH_SUFFIXES
        .iter()
        .find_map(|suffix| slug.strip_suffix(suffix))
        .filter(|base| !base.is_empty())
        .unwrap_or(slug);
    base.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The favicon of the site behind an MCP server: its origin, without the
/// `mcp.` label vendors serve MCP under (`https://mcp.example.com/mcp` →
/// `https://example.com/favicon.ico`). `None` when `server` is no https URL.
pub(super) fn favicon(server: &str) -> Option<String> {
    let url = Url::parse(server).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?;
    let site = host
        .strip_prefix("mcp.")
        .filter(|rest| rest.contains('.'))
        .unwrap_or(host);
    Some(format!("https://{site}/favicon.ico"))
}
