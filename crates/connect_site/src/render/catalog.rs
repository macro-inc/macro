//! The public catalog page, rendered from the same entries the API serves.

use connect_client::wire::{
    ApiAuth, CatalogEntry, CatalogStatus, ClientRegistration, Connector, OrgSetup,
};
use html_escape::{encode_double_quoted_attribute as attribute, encode_text as text};

use crate::render as site;

const INTRO: &str = r#"<span class="label">Catalog</span>
<h1>Every tool, and how it connects</h1>
<p class="lede intro">The tools Macro Connect reaches, through the vendor's own MCP server unless the entry says otherwise. The same list as JSON is at <a href="/v1/catalog?status=all">/v1/catalog?status=all</a>.</p>
"#;

fn auth_label(entry: &CatalogEntry) -> &'static str {
    if entry.customer_app {
        return "OAuth, through an app your workspace owns";
    }
    match entry.client_registration {
        ClientRegistration::OwnApp => "OAuth, through Macro Connect's own app",
        ClientRegistration::Dcr => "OAuth, with dynamic client registration",
        ClientRegistration::Cimd => "OAuth, with a client ID metadata document",
        ClientRegistration::ApiKey => "API key",
        ClientRegistration::CustomerApp => "OAuth, through an app your workspace owns",
    }
}

fn access_label(entry: &CatalogEntry) -> &'static str {
    if entry.connector == Connector::Api {
        "API connector: Macro Connect's own MCP over the vendor's API, plus the API"
    } else if entry.api_auth == Some(ApiAuth::ApiKey) {
        "MCP + API key"
    } else if entry.access.iter().any(|access| access == "api") {
        "MCP + API"
    } else {
        "MCP"
    }
}

fn org_setup(setup: &OrgSetup) -> String {
    let title = if setup.required {
        "Your organization's admin has to set this up first"
    } else {
        "Your organization's admin can set up more access"
    };
    let steps: String = setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", text(step)))
        .collect();
    let url = setup
        .allowlist_url
        .as_deref()
        .map_or_else(String::new, |url| {
            format!("<p><code>{}</code></p>", text(url))
        });
    format!(
        r#"<details><summary>{title}</summary><p>{summary}</p><ol>{steps}</ol>{url}<p><a href="{settings}">Open the vendor's settings</a></p></details>"#,
        summary = text(&setup.summary),
        settings = attribute(&setup.settings_url),
    )
}

fn row(entry: &CatalogEntry) -> String {
    let icon = entry.icon_url.as_deref().map_or_else(
        || r#"<span class="blank"></span>"#.to_owned(),
        |url| {
            format!(
                r#"<img src="{}" alt="" width="32" height="32" loading="lazy">"#,
                attribute(url)
            )
        },
    );
    format!(
        r#"<li id="{id}">{icon}<div><h3>{name}</h3><p>{description}</p><p class="auth">{access}. {auth}.</p>{setup}</div></li>
"#,
        id = attribute(&entry.id),
        name = text(&entry.name),
        description = text(&entry.description),
        access = access_label(entry),
        auth = auth_label(entry),
        setup = entry.org_setup.as_ref().map_or_else(String::new, org_setup),
    )
}

fn section(title: &str, entries: &[&CatalogEntry]) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let rows: String = entries.iter().map(|entry| row(entry)).collect();
    format!("<h2>{title} ({})</h2>\n<ul>\n{rows}</ul>\n", entries.len())
}

/// The whole page: apps people can connect, then the ones they can't yet.
pub fn render(entries: &[CatalogEntry], signup: bool) -> String {
    let mut sorted: Vec<&CatalogEntry> = entries.iter().collect();
    sorted.sort_by_key(|entry| entry.name.to_lowercase());
    let (live, pending): (Vec<_>, Vec<_>) = sorted
        .into_iter()
        .partition(|entry| entry.status == CatalogStatus::Live);
    let body = format!(
        r#"<div class="wrap page catalog">{INTRO}{}{}</div>"#,
        section("Available", &live),
        section("Not available yet", &pending)
    );
    site::page("Catalog | Macro Connect", &body, signup)
}

#[cfg(test)]
mod test;
