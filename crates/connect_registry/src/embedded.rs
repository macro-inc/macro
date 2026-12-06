use super::EmbeddedApp;

pub(super) const EMBEDDED: &[EmbeddedApp] = &[
    EmbeddedApp {
        directory: "airtable",
        toml: include_str!("../apps/airtable/app.toml"),
        icon_svg: Some(include_str!("../apps/airtable/icon.svg")),
    },
    EmbeddedApp {
        directory: "apify",
        toml: include_str!("../apps/apify/app.toml"),
        icon_svg: Some(include_str!("../apps/apify/icon.svg")),
    },
    EmbeddedApp {
        directory: "apollo",
        toml: include_str!("../apps/apollo/app.toml"),
        icon_svg: None,
    },
    EmbeddedApp {
        directory: "asana",
        toml: include_str!("../apps/asana/app.toml"),
        icon_svg: Some(include_str!("../apps/asana/icon.svg")),
    },
    EmbeddedApp {
        directory: "attio",
        toml: include_str!("../apps/attio/app.toml"),
        icon_svg: Some(include_str!("../apps/attio/icon.svg")),
    },
    EmbeddedApp {
        directory: "autodesk",
        toml: include_str!("../apps/autodesk/app.toml"),
        icon_svg: Some(include_str!("../apps/autodesk/icon.svg")),
    },
    EmbeddedApp {
        directory: "autodesk_fusion",
        toml: include_str!("../apps/autodesk_fusion/app.toml"),
        icon_svg: Some(include_str!("../apps/autodesk_fusion/icon.svg")),
    },
    EmbeddedApp {
        directory: "calendly",
        toml: include_str!("../apps/calendly/app.toml"),
        icon_svg: Some(include_str!("../apps/calendly/icon.svg")),
    },
    EmbeddedApp {
        directory: "canva",
        toml: include_str!("../apps/canva/app.toml"),
        icon_svg: Some(include_str!("../apps/canva/icon.svg")),
    },
    EmbeddedApp {
        directory: "clickup",
        toml: include_str!("../apps/clickup/app.toml"),
        icon_svg: Some(include_str!("../apps/clickup/icon.svg")),
    },
    EmbeddedApp {
        directory: "cloudflare",
        toml: include_str!("../apps/cloudflare/app.toml"),
        icon_svg: Some(include_str!("../apps/cloudflare/icon.svg")),
    },
    EmbeddedApp {
        directory: "coda",
        toml: include_str!("../apps/coda/app.toml"),
        icon_svg: Some(include_str!("../apps/coda/icon.svg")),
    },
    EmbeddedApp {
        directory: "confluence",
        toml: include_str!("../apps/confluence/app.toml"),
        icon_svg: Some(include_str!("../apps/confluence/icon.svg")),
    },
    EmbeddedApp {
        directory: "datadog",
        toml: include_str!("../apps/datadog/app.toml"),
        icon_svg: Some(include_str!("../apps/datadog/icon.svg")),
    },
    EmbeddedApp {
        directory: "datadog_us5",
        toml: include_str!("../apps/datadog_us5/app.toml"),
        icon_svg: Some(include_str!("../apps/datadog_us5/icon.svg")),
    },
    EmbeddedApp {
        directory: "dialpad",
        toml: include_str!("../apps/dialpad/app.toml"),
        icon_svg: None,
    },
    EmbeddedApp {
        directory: "discord",
        toml: include_str!("../apps/discord/app.toml"),
        icon_svg: Some(include_str!("../apps/discord/icon.svg")),
    },
    EmbeddedApp {
        directory: "dropbox",
        toml: include_str!("../apps/dropbox/app.toml"),
        icon_svg: Some(include_str!("../apps/dropbox/icon.svg")),
    },
    EmbeddedApp {
        directory: "exa",
        toml: include_str!("../apps/exa/app.toml"),
        icon_svg: Some(include_str!("../apps/exa/icon.svg")),
    },
    EmbeddedApp {
        directory: "float",
        toml: include_str!("../apps/float/app.toml"),
        icon_svg: Some(include_str!("../apps/float/icon.svg")),
    },
    EmbeddedApp {
        directory: "figma",
        toml: include_str!("../apps/figma/app.toml"),
        icon_svg: Some(include_str!("../apps/figma/icon.svg")),
    },
    EmbeddedApp {
        directory: "github",
        toml: include_str!("../apps/github/app.toml"),
        icon_svg: Some(include_str!("../apps/github/icon.svg")),
    },
    EmbeddedApp {
        directory: "gmail",
        toml: include_str!("../apps/gmail/app.toml"),
        icon_svg: Some(include_str!("../apps/gmail/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_ads",
        toml: include_str!("../apps/google_ads/app.toml"),
        icon_svg: Some(include_str!("../apps/google_ads/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_analytics",
        toml: include_str!("../apps/google_analytics/app.toml"),
        icon_svg: Some(include_str!("../apps/google_analytics/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_bigquery",
        toml: include_str!("../apps/google_bigquery/app.toml"),
        icon_svg: Some(include_str!("../apps/google_bigquery/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_calendar",
        toml: include_str!("../apps/google_calendar/app.toml"),
        icon_svg: Some(include_str!("../apps/google_calendar/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_chat",
        toml: include_str!("../apps/google_chat/app.toml"),
        icon_svg: Some(include_str!("../apps/google_chat/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_classroom",
        toml: include_str!("../apps/google_classroom/app.toml"),
        icon_svg: Some(include_str!("../apps/google_classroom/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_docs",
        toml: include_str!("../apps/google_docs/app.toml"),
        icon_svg: Some(include_str!("../apps/google_docs/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_drive",
        toml: include_str!("../apps/google_drive/app.toml"),
        icon_svg: Some(include_str!("../apps/google_drive/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_forms",
        toml: include_str!("../apps/google_forms/app.toml"),
        icon_svg: Some(include_str!("../apps/google_forms/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_meet",
        toml: include_str!("../apps/google_meet/app.toml"),
        icon_svg: Some(include_str!("../apps/google_meet/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_search_console",
        toml: include_str!("../apps/google_search_console/app.toml"),
        icon_svg: Some(include_str!("../apps/google_search_console/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_sheets",
        toml: include_str!("../apps/google_sheets/app.toml"),
        icon_svg: Some(include_str!("../apps/google_sheets/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_slides",
        toml: include_str!("../apps/google_slides/app.toml"),
        icon_svg: Some(include_str!("../apps/google_slides/icon.svg")),
    },
    EmbeddedApp {
        directory: "google_tasks",
        toml: include_str!("../apps/google_tasks/app.toml"),
        icon_svg: Some(include_str!("../apps/google_tasks/icon.svg")),
    },
    EmbeddedApp {
        directory: "grafana",
        toml: include_str!("../apps/grafana/app.toml"),
        icon_svg: Some(include_str!("../apps/grafana/icon.svg")),
    },
    EmbeddedApp {
        directory: "granola",
        toml: include_str!("../apps/granola/app.toml"),
        icon_svg: Some(include_str!("../apps/granola/icon.svg")),
    },
    EmbeddedApp {
        directory: "highlevel",
        toml: include_str!("../apps/highlevel/app.toml"),
        icon_svg: Some(include_str!("../apps/highlevel/icon.svg")),
    },
    EmbeddedApp {
        directory: "hubspot",
        toml: include_str!("../apps/hubspot/app.toml"),
        icon_svg: Some(include_str!("../apps/hubspot/icon.svg")),
    },
    EmbeddedApp {
        directory: "jira",
        toml: include_str!("../apps/jira/app.toml"),
        icon_svg: Some(include_str!("../apps/jira/icon.svg")),
    },
    EmbeddedApp {
        directory: "klaviyo",
        toml: include_str!("../apps/klaviyo/app.toml"),
        icon_svg: None,
    },
    EmbeddedApp {
        directory: "linear",
        toml: include_str!("../apps/linear/app.toml"),
        icon_svg: Some(include_str!("../apps/linear/icon.svg")),
    },
    EmbeddedApp {
        directory: "mercury",
        toml: include_str!("../apps/mercury/app.toml"),
        icon_svg: Some(include_str!("../apps/mercury/icon.svg")),
    },
    EmbeddedApp {
        directory: "meta_ads",
        toml: include_str!("../apps/meta_ads/app.toml"),
        icon_svg: Some(include_str!("../apps/meta_ads/icon.svg")),
    },
    EmbeddedApp {
        directory: "monday",
        toml: include_str!("../apps/monday/app.toml"),
        icon_svg: None,
    },
    EmbeddedApp {
        directory: "netlify",
        toml: include_str!("../apps/netlify/app.toml"),
        icon_svg: Some(include_str!("../apps/netlify/icon.svg")),
    },
    EmbeddedApp {
        directory: "notion",
        toml: include_str!("../apps/notion/app.toml"),
        icon_svg: Some(include_str!("../apps/notion/icon.svg")),
    },
    EmbeddedApp {
        directory: "paypal",
        toml: include_str!("../apps/paypal/app.toml"),
        icon_svg: Some(include_str!("../apps/paypal/icon.svg")),
    },
    EmbeddedApp {
        directory: "pipedrive",
        toml: include_str!("../apps/pipedrive/app.toml"),
        icon_svg: None,
    },
    EmbeddedApp {
        directory: "posthog",
        toml: include_str!("../apps/posthog/app.toml"),
        icon_svg: Some(include_str!("../apps/posthog/icon.svg")),
    },
    EmbeddedApp {
        directory: "quo",
        toml: include_str!("../apps/quo/app.toml"),
        icon_svg: Some(include_str!("../apps/quo/icon.svg")),
    },
    EmbeddedApp {
        directory: "recruitcrm",
        toml: include_str!("../apps/recruitcrm/app.toml"),
        icon_svg: Some(include_str!("../apps/recruitcrm/icon.svg")),
    },
    EmbeddedApp {
        directory: "sentry",
        toml: include_str!("../apps/sentry/app.toml"),
        icon_svg: Some(include_str!("../apps/sentry/icon.svg")),
    },
    EmbeddedApp {
        directory: "shopify",
        toml: include_str!("../apps/shopify/app.toml"),
        icon_svg: Some(include_str!("../apps/shopify/icon.svg")),
    },
    EmbeddedApp {
        directory: "slack",
        toml: include_str!("../apps/slack/app.toml"),
        icon_svg: Some(include_str!("../apps/slack/icon.svg")),
    },
    EmbeddedApp {
        directory: "stripe",
        toml: include_str!("../apps/stripe/app.toml"),
        icon_svg: Some(include_str!("../apps/stripe/icon.svg")),
    },
    EmbeddedApp {
        directory: "supabase",
        toml: include_str!("../apps/supabase/app.toml"),
        icon_svg: Some(include_str!("../apps/supabase/icon.svg")),
    },
    EmbeddedApp {
        directory: "todoist",
        toml: include_str!("../apps/todoist/app.toml"),
        icon_svg: Some(include_str!("../apps/todoist/icon.svg")),
    },
    EmbeddedApp {
        directory: "trello",
        toml: include_str!("../apps/trello/app.toml"),
        icon_svg: Some(include_str!("../apps/trello/icon.svg")),
    },
    EmbeddedApp {
        directory: "typeform",
        toml: include_str!("../apps/typeform/app.toml"),
        icon_svg: Some(include_str!("../apps/typeform/icon.svg")),
    },
    EmbeddedApp {
        directory: "vercel",
        toml: include_str!("../apps/vercel/app.toml"),
        icon_svg: Some(include_str!("../apps/vercel/icon.svg")),
    },
    EmbeddedApp {
        directory: "webflow",
        toml: include_str!("../apps/webflow/app.toml"),
        icon_svg: Some(include_str!("../apps/webflow/icon.svg")),
    },
    EmbeddedApp {
        directory: "wispr_flow",
        toml: include_str!("../apps/wispr_flow/app.toml"),
        icon_svg: Some(include_str!("../apps/wispr_flow/icon.svg")),
    },
    EmbeddedApp {
        directory: "youtube",
        toml: include_str!("../apps/youtube/app.toml"),
        icon_svg: Some(include_str!("../apps/youtube/icon.svg")),
    },
    EmbeddedApp {
        directory: "zendesk",
        toml: include_str!("../apps/zendesk/app.toml"),
        icon_svg: Some(include_str!("../apps/zendesk/icon.svg")),
    },
];
