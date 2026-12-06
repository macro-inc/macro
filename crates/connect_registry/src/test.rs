use super::*;

#[test]
fn every_app_toml_parses() {
    let apps = all_apps().expect("embedded registry must parse");
    assert_eq!(apps.len(), 67);
    assert!(apps.iter().all(|app| !app.name.is_empty()));
}

#[test]
fn only_conformant_candidates_are_live() {
    let live: HashSet<_> = all_apps()
        .expect("embedded registry must parse")
        .iter()
        .filter(|app| app.status == Status::Live)
        .map(|app| app.id.as_str())
        .collect();
    assert_eq!(
        live,
        HashSet::from([
            "airtable",
            "apify",
            "apollo",
            "attio",
            "calendly",
            "clickup",
            "cloudflare",
            "coda",
            "confluence",
            "datadog",
            "datadog_us5",
            "dropbox",
            "exa",
            "float",
            "github",
            "gmail",
            "google_analytics",
            "google_calendar",
            "google_docs",
            "google_slides",
            "google_classroom",
            "google_chat",
            "google_bigquery",
            "google_drive",
            "google_forms",
            "youtube",
            "google_meet",
            "google_tasks",
            "google_search_console",
            "google_sheets",
            "grafana",
            "granola",
            "hubspot",
            "jira",
            "klaviyo",
            "linear",
            "mercury",
            "meta_ads",
            "monday",
            "netlify",
            "notion",
            "paypal",
            "pipedrive",
            "posthog",
            "quo",
            "sentry",
            "slack",
            "stripe",
            "supabase",
            "todoist",
            "trello",
            "typeform",
            "vercel",
            "webflow",
            "wispr_flow",
            "zendesk",
        ])
    );
}

#[test]
fn app_ids_are_unique_and_match_directories() {
    let apps = all_apps().expect("embedded registry must parse");
    let ids: HashSet<_> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(ids.len(), apps.len());

    let root = format!("{}/apps", env!("CARGO_MANIFEST_DIR"));
    let directories: HashSet<_> = std::fs::read_dir(root)
        .expect("registry directory exists")
        .map(|entry| {
            entry
                .expect("registry directory entry")
                .file_name()
                .into_string()
                .expect("app directory is UTF-8")
        })
        .collect();
    assert_eq!(ids, directories.iter().map(String::as_str).collect());
}

#[test]
fn pipedream_slugs_belong_to_at_most_one_app() {
    let apps = all_apps().expect("embedded registry must parse");
    let mut slugs = HashSet::new();
    for app in apps {
        for slug in &app.pipedream_app_slugs {
            assert!(slugs.insert(slug), "duplicate Pipedream slug: {slug}");
        }
    }
}

#[test]
fn mcp_urls_are_https() {
    let apps = all_apps().expect("embedded registry must parse");
    for app in apps
        .iter()
        .filter(|app| app.connector == Connector::VendorMcp)
    {
        assert_eq!(
            Url::parse(&app.mcp_url_for(Some("tenant")))
                .expect("valid URL")
                .scheme(),
            "https"
        );
    }
}

#[test]
fn google_drive_is_an_api_connector_with_one_consent() {
    let apps = all_apps().expect("embedded registry must parse");
    let drive = apps
        .iter()
        .find(|app| app.id.as_str() == "google_drive")
        .expect("google_drive is in the catalog");
    assert_eq!(drive.connector, Connector::Api);
    assert!(drive.mcp_url.is_empty());
    assert!(drive.api.as_ref().is_some_and(|api| api.serves_mcp));
}

/// Fusion's MCP and APS sign in at different authorization servers, and a
/// token is exported per app id: two entries, one consent each.
#[test]
fn autodesk_is_an_api_connector_beside_fusions_own_mcp() {
    let apps = all_apps().expect("embedded registry must parse");
    let find = |id: &str| apps.iter().find(|app| app.id.as_str() == id).unwrap();
    let aps = find("autodesk");
    assert_eq!(aps.connector, Connector::Api);
    assert_eq!(aps.client_registration, ClientRegistration::OwnApp);
    let api = aps.api.as_ref().expect("autodesk has an [api] flow");
    assert!(api.serves_mcp);
    assert_eq!(api.token_request, ApiTokenRequest::FormPost);
    assert_eq!(
        api.token_url,
        "https://developer.api.autodesk.com/authentication/v2/token"
    );
    assert_eq!(
        aps.revocation_for(true),
        Some((
            Revocation::Rfc7009,
            "https://developer.api.autodesk.com/authentication/v2/revoke"
        ))
    );
    let fusion = find("autodesk_fusion");
    assert_eq!(fusion.connector, Connector::VendorMcp);
    assert_eq!(fusion.client_registration, ClientRegistration::Cimd);
    assert!(fusion.api.is_none());
    assert_eq!(
        fusion.revocation_for(false),
        Some((
            Revocation::Rfc7009,
            "https://developer.api.autodesk.com/mcpauth/v1/revoke"
        ))
    );
}

#[test]
fn slack_installs_a_bot_beside_the_users_grant() {
    let apps = all_apps().expect("embedded registry must parse");
    let slack = apps
        .iter()
        .find(|app| app.id.as_str() == "slack")
        .expect("slack is in the catalog");
    let api = slack.api.as_ref().expect("slack has an [api] flow");
    assert_eq!(
        api.authorization_url,
        "https://slack.com/oauth/v2/authorize"
    );
    assert_eq!(api.token_url, "https://slack.com/api/oauth.v2.access");
    assert_eq!(api.scope_param, "user_scope");
    assert_eq!(
        api.authorize_params.get("scope").map(String::as_str),
        Some("team:read")
    );
    assert_eq!(api.token_response, ApiTokenResponse::SlackV2);
    assert!(api.serves_mcp);
    // Every other app asks for its scopes as `scope`, answered the standard way.
    for app in apps.iter().filter(|app| app.id.as_str() != "slack") {
        if let Some(api) = &app.api {
            assert_eq!(api.scope_param, "scope", "{}", app.id.as_str());
            assert_eq!(
                api.token_response,
                ApiTokenResponse::Standard,
                "{}",
                app.id.as_str()
            );
        }
    }
}

#[test]
fn live_apps_have_an_icon_or_a_known_official_svg_gap() {
    let apps = all_apps().expect("embedded registry must parse");
    for app in apps {
        if app.status == Status::Live && app.icon_svg.is_none() {
            assert!(
                NO_OFFICIAL_SVG_ICON.contains(&app.id.as_str()),
                "{}",
                app.id
            );
        }
        if let Some(icon) = app.icon_svg {
            assert!(icon.starts_with("<svg"), "{}", app.id);
            assert!(icon.len() < 10_000, "{}", app.id);
            assert_icon_reads_on_both_themes(app.id.as_str(), icon);
        }
    }
    let absent: HashSet<_> = apps
        .iter()
        .filter(|app| app.icon_svg.is_none())
        .map(|app| app.id.as_str())
        .collect();
    assert_eq!(absent, NO_OFFICIAL_SVG_ICON.iter().copied().collect());
}

/// Customers render icons as images on backgrounds Connect can't see, so a
/// mark can't inherit a colour or react to the OS theme, and some painted
/// colour must stand out on white and on near-black.
fn assert_icon_reads_on_both_themes(id: &str, icon: &str) {
    for banned in ["currentColor", "<style", "<script"] {
        assert!(!icon.contains(banned), "{id} uses {banned}");
    }
    let colors: Vec<f64> = ["fill=\"", "stop-color=\""]
        .iter()
        .flat_map(|attr| icon.split(attr).skip(1))
        .filter_map(|rest| relative_luminance(rest.split('"').next()?))
        .collect();
    let stands_out = |background: f64| {
        colors.iter().any(|color| {
            (color.max(background) + 0.05) / (color.min(background) + 0.05) >= MIN_ICON_CONTRAST
        })
    };
    assert!(stands_out(1.0), "{id} disappears on a light theme");
    assert!(stands_out(0.006), "{id} disappears on a dark theme");
}

const MIN_ICON_CONTRAST: f64 = 1.5;

/// WCAG relative luminance of a `#rgb`, `#rrggbb`, `white`, or `black`
/// paint; `None` for anything else (`none`, gradient references).
fn relative_luminance(paint: &str) -> Option<f64> {
    let hex = match paint {
        "white" => "ffffff".to_owned(),
        "black" => "000000".to_owned(),
        _ => {
            let digits = paint.strip_prefix('#')?;
            match digits.len() {
                3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
                6 => digits.to_owned(),
                _ => return None,
            }
        }
    };
    let channel = |start: usize| -> Option<f64> {
        let value = f64::from(u8::from_str_radix(hex.get(start..start + 2)?, 16).ok()?) / 255.0;
        Some(if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

#[test]
fn icon_check_rejects_a_mark_lost_on_one_theme() {
    let lost_on_dark = std::panic::catch_unwind(|| {
        assert_icon_reads_on_both_themes("x", "<svg><path fill=\"#000000\"/></svg>");
    });
    assert!(lost_on_dark.is_err());
    let inherits_black = std::panic::catch_unwind(|| {
        assert_icon_reads_on_both_themes("x", "<svg><path d=\"M0 0\"/></svg>");
    });
    assert!(inherits_black.is_err());
    assert_icon_reads_on_both_themes("x", "<svg><path fill=\"#5E6AD2\"/></svg>");
}

#[test]
fn app_ids_reject_invalid_shapes() {
    for invalid in ["", "GitHub", "-github", "github/path", "github space"] {
        assert!(AppId::parse(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        AppId::parse("github_2").expect("valid id").as_str(),
        "github_2"
    );
}

#[test]
fn org_setup_needs_a_summary_steps_and_an_https_settings_url() {
    let valid = || OrgSetup {
        summary: "An admin allows it.".to_owned(),
        steps: vec!["Allow it.".to_owned()],
        settings_url: "https://vendor.example/settings".to_owned(),
        required: true,
        allowlist: None,
    };
    assert!(valid().is_valid());
    for invalid in [
        OrgSetup {
            summary: " ".to_owned(),
            ..valid()
        },
        OrgSetup {
            steps: vec![],
            ..valid()
        },
        OrgSetup {
            steps: vec![String::new()],
            ..valid()
        },
        OrgSetup {
            settings_url: "http://vendor.example".to_owned(),
            ..valid()
        },
        OrgSetup {
            settings_url: "Settings > MCP".to_owned(),
            ..valid()
        },
    ] {
        assert!(!invalid.is_valid(), "{invalid:?}");
    }
}

#[test]
fn datadog_requires_its_admin_to_add_the_callback() {
    let apps = all_apps().expect("embedded registry must parse");
    for id in ["datadog", "datadog_us5"] {
        let datadog = apps.iter().find(|app| app.id.as_str() == id).unwrap();
        let setup = datadog.org_setup.as_ref().unwrap();
        assert!(setup.required, "{id}");
        assert_eq!(setup.allowlist, Some(OrgAllowlist::Callback), "{id}");
    }
}

#[test]
fn every_google_app_revokes_at_google() {
    let google = all_apps().unwrap().iter().filter(|app| {
        app.mcp_url.contains(".googleapis.com")
            || app
                .api
                .as_ref()
                .is_some_and(|api| api.token_url.contains(".googleapis.com"))
    });
    let revocation = google
        .map(|app| (app.id.as_str(), app.revocation_url.as_deref()))
        .collect::<Vec<_>>();
    assert!(revocation.iter().any(|(id, _)| *id == "google_drive"));
    for (id, url) in revocation {
        assert_eq!(url, Some("https://oauth2.googleapis.com/revoke"), "{id}");
    }
}

#[test]
fn revocation_styles_name_their_own_endpoint() {
    let app = |fields: &str| -> App {
        toml::from_str(&format!(
            "id = \"x\"\nname = \"X\"\ndescription = \"x\"\naccess = [\"mcp\"]\n\
             mcp_url = \"https://mcp.example.com\"\nclient_registration = \"dcr\"\n\
             scopes = []\n{fields}\npipedream_app_slugs = []\nstatus = \"live\"\n\
             probed = 2026-11-18\n"
        ))
        .unwrap()
    };
    let default = app("revocation_url = \"https://example.com/revoke\"\nrevokes = \"token\"");
    assert_eq!(default.revocation, Revocation::Token);
    assert!(default.revocation_is_valid());
    assert!(app("").revocation_is_valid());
    for valid in [
        "revocation_url = \"https://example.com/revoke\"\nrevocation = \"rfc7009\"\nrevokes = \"token\"",
        "revocation_url = \"https://slack.com/api/auth.revoke\"\nrevocation = \"slack\"\nrevokes = \"grant\"",
        "revocation_url = \"https://example.com/applications/{client_id}/token\"\nrevocation = \"github\"\nrevokes = \"token\"",
    ] {
        assert!(app(valid).revocation_is_valid(), "{valid}");
    }
    for invalid in [
        // What a revoke kills is recorded with every endpoint, and only there.
        "revocation_url = \"https://example.com/revoke\"",
        "revokes = \"grant\"",
        "revocation = \"rfc7009\"",
        "revocation = \"meta\"",
        "revocation_url = \"http://example.com/revoke\"\nrevocation = \"rfc7009\"",
        "revocation_url = \"https://example.com/applications/grant\"\nrevocation = \"github\"",
        "revocation_url = \"https://example.com/{client_id}\"\nrevocation = \"rfc7009\"",
    ] {
        assert!(!app(invalid).revocation_is_valid(), "{invalid}");
    }
    assert!(toml::from_str::<App>("revocation = \"bogus\"").is_err());
}

#[test]
fn live_apps_revoke_wherever_their_vendor_can() {
    let styles = all_apps()
        .unwrap()
        .iter()
        .filter(|app| app.status == Status::Live && app.revocation_url.is_some())
        .map(|app| (app.id.as_str(), app.revocation))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(styles.get("slack"), Some(&Revocation::Slack));
    assert_eq!(styles.get("meta_ads"), Some(&Revocation::Meta));
    assert_eq!(styles.get("dropbox"), Some(&Revocation::Bearer));
    assert_eq!(styles.get("linear"), Some(&Revocation::Bearer));
    let notion = all_apps()
        .unwrap()
        .iter()
        .find(|app| app.id.as_str() == "notion")
        .unwrap();
    assert_eq!(
        notion.revocation_for(false),
        Some((Revocation::Rfc7009, "https://mcp.notion.com/token"))
    );
    assert_eq!(
        notion.revocation_for(true),
        Some((
            Revocation::JsonBasic,
            "https://api.notion.com/v1/oauth/revoke"
        ))
    );
    assert_eq!(styles.get("github"), Some(&Revocation::Github));
    assert_eq!(styles.get("google_drive"), Some(&Revocation::Token));
    for id in [
        "apollo",
        "attio",
        "cloudflare",
        "confluence",
        "exa",
        "granola",
        "jira",
        "klaviyo",
        "mercury",
        "monday",
        "notion",
        "paypal",
        "pipedrive",
        "posthog",
        "quo",
        "sentry",
        "stripe",
        "todoist",
        "trello",
        "vercel",
        "webflow",
    ] {
        assert_eq!(styles.get(id), Some(&Revocation::Rfc7009), "{id}");
    }
}

#[test]
fn zendesk_takes_the_account_subdomain_in_its_mcp_url() {
    let zendesk = all_apps()
        .unwrap()
        .iter()
        .find(|app| app.id.as_str() == "zendesk")
        .unwrap();
    assert!(zendesk.tenant.is_some());
    for input in [
        "macro-10283",
        " Macro-10283 ",
        "macro-10283.zendesk.com",
        "https://macro-10283.zendesk.com/agent/dashboard",
    ] {
        let tenant = zendesk.normalize_tenant(input).expect(input);
        assert_eq!(
            zendesk.mcp_url_for(Some(&tenant)),
            "https://macro-10283.zendesk.com/mcp"
        );
    }
    for input in [
        "",
        "-macro",
        "macro-",
        "evil.com/x",
        "macro.evil.com",
        "macro_1",
        "a.b.zendesk.com",
        &"a".repeat(64),
    ] {
        assert_eq!(zendesk.normalize_tenant(input), None, "{input}");
    }
}

fn app(id: &str) -> &'static App {
    all_apps()
        .unwrap()
        .iter()
        .find(|app| app.id.as_str() == id)
        .unwrap()
}

/// One Datadog entry; the user picks the site their org is on, and each site
/// is its own MCP server.
#[test]
fn datadog_takes_its_site_from_a_list() {
    let datadog = app("datadog");
    for (site, url) in [
        ("datadoghq.com", "https://mcp.datadoghq.com/v1/mcp"),
        ("us3.datadoghq.com", "https://mcp.us3.datadoghq.com/v1/mcp"),
        ("us5.datadoghq.com", "https://mcp.us5.datadoghq.com/v1/mcp"),
        ("datadoghq.eu", "https://mcp.datadoghq.eu/v1/mcp"),
        ("uk1.datadoghq.com", "https://mcp.uk1.datadoghq.com/v1/mcp"),
        ("ap1.datadoghq.com", "https://mcp.ap1.datadoghq.com/v1/mcp"),
        ("ap2.datadoghq.com", "https://mcp.ap2.datadoghq.com/v1/mcp"),
    ] {
        for input in [site.to_owned(), format!(" {} ", site.to_ascii_uppercase())] {
            let tenant = datadog.normalize_tenant(&input).expect(site);
            assert_eq!(datadog.mcp_url_for(Some(&tenant)), url);
        }
    }
    assert_eq!(datadog.tenant.as_ref().unwrap().choices.len(), 7);
    // Nothing typed reaches a server that isn't one of Datadog's.
    for input in [
        "",
        "us5",
        "US5 (us5.datadoghq.com)",
        "https://us5.datadoghq.com",
        "evil.com",
        "us5.datadoghq.com.evil.com",
        "mock-tenant",
    ] {
        assert_eq!(datadog.normalize_tenant(input), None, "{input}");
    }
}

/// Every Datadog connection made before the site was asked for is on US1.
#[test]
fn datadog_connections_without_a_site_stay_on_us1() {
    let datadog = app("datadog");
    assert_eq!(
        datadog.mcp_url_for(datadog.legacy_tenant()),
        "https://mcp.datadoghq.com/v1/mcp"
    );
    assert_eq!(app("zendesk").legacy_tenant(), None);
    assert_eq!(app("notion").legacy_tenant(), None);
}

/// The admin's page is the one on their own site.
#[test]
fn datadog_org_setup_points_at_the_chosen_site() {
    let datadog = app("datadog");
    let us5 = datadog.org_setup_for(Some("us5.datadoghq.com")).unwrap();
    assert_eq!(
        us5.settings_url,
        "https://us5.datadoghq.com/organization-settings/mcp#mcp-oauth-redirect-urls"
    );
    assert_eq!(us5.steps, datadog.org_setup.as_ref().unwrap().steps);
    let unchosen = datadog.org_setup_for(None).unwrap();
    assert_eq!(
        unchosen.settings_url,
        datadog.org_setup.as_ref().unwrap().settings_url
    );
    let unknown = datadog.org_setup_for(Some("elsewhere")).unwrap();
    assert_eq!(
        unknown.settings_url,
        datadog.org_setup.as_ref().unwrap().settings_url
    );
    let zendesk = app("zendesk");
    assert_eq!(
        zendesk.org_setup_for(Some("acme")).unwrap().settings_url,
        zendesk.org_setup.as_ref().unwrap().settings_url
    );
    assert!(app("notion").org_setup_for(None).is_none());
}

/// The old US5 entry keeps its connections but leaves the listing to the
/// entry whose US5 choice reaches the same server.
#[test]
fn datadog_us5_is_superseded_by_datadog() {
    let us5 = app("datadog_us5");
    assert_eq!(
        us5.superseded_by.as_ref().map(AppId::as_str),
        Some("datadog")
    );
    assert_eq!(us5.status, Status::Live);
    let datadog = app("datadog");
    assert_eq!(datadog.superseded_by, None);
    assert_eq!(datadog.mcp_url_for(Some("us5.datadoghq.com")), us5.mcp_url);
    assert!(superseded_by_is_valid(us5, Some(datadog)));
    assert!(!superseded_by_is_valid(us5, None));
    assert!(!superseded_by_is_valid(us5, Some(app("notion"))));
    assert!(!superseded_by_is_valid(datadog, Some(us5)));
}

#[test]
fn tenant_choices_must_each_reach_https_and_cover_legacy() {
    let choice = |value: &str| TenantChoice {
        value: value.to_owned(),
        label: value.to_owned(),
        settings_url: None,
    };
    let valid = || Tenant {
        label: "Site".to_owned(),
        help: "Where your account is.".to_owned(),
        byo: None,
        choices: vec![choice("a.example.com"), choice("b.example.com")],
        legacy: Some("a.example.com".to_owned()),
    };
    let url = "https://mcp.{tenant}/mcp";
    assert!(valid().choices_are_valid(url));
    assert!(
        Tenant {
            choices: vec![],
            legacy: None,
            ..valid()
        }
        .choices_are_valid(url)
    );
    for invalid in [
        Tenant {
            legacy: Some("c.example.com".to_owned()),
            ..valid()
        },
        Tenant {
            choices: vec![],
            ..valid()
        },
        Tenant {
            choices: vec![choice("a.example.com"), choice("a.example.com")],
            ..valid()
        },
        Tenant {
            choices: vec![choice("a.example.com"), choice("")],
            ..valid()
        },
        Tenant {
            choices: vec![choice("a.example.com"), choice(" b.example.com")],
            ..valid()
        },
        Tenant {
            choices: vec![
                choice("a.example.com"),
                TenantChoice {
                    settings_url: Some("http://b.example.com".to_owned()),
                    ..choice("b.example.com")
                },
            ],
            ..valid()
        },
        Tenant {
            choices: vec![
                choice("a.example.com"),
                TenantChoice {
                    label: " ".to_owned(),
                    ..choice("b.example.com")
                },
            ],
            ..valid()
        },
        Tenant {
            byo: Some(Byo::Optional),
            ..valid()
        },
    ] {
        assert!(!invalid.choices_are_valid(url), "{invalid:?}");
    }
}

#[test]
fn an_app_without_a_tenant_takes_none() {
    let notion = all_apps()
        .unwrap()
        .iter()
        .find(|app| app.id.as_str() == "notion")
        .unwrap();
    assert_eq!(notion.normalize_tenant("acme"), None);
    assert_eq!(notion.mcp_url_for(None), notion.mcp_url);
}

/// HighLevel is an API connector on Connect's own Marketplace app: one
/// consent, at its sub-account chooser, covers the MCP and the API. It asks
/// for scopes HighLevel lists, plus the Marketplace app's `oauth.*` ones (its
/// installed locations, a location token from an agency's), and none of those
/// the chooser refuses ("Invalid scope(s)").
#[test]
fn highlevel_is_an_api_connector_asking_for_scopes_its_chooser_accepts() {
    const REFUSED: &[&str] = &[
        "emails/templates.readonly",
        "emails/templates.write",
        "emails/campaigns.readonly",
        "emails/campaigns.write",
        "emails/stats.readonly",
        "files.readonly",
        "socialplanner/comments.readonly",
        "socialplanner/comments.write",
    ];
    const MARKETPLACE: &[&str] = &["oauth.readonly", "oauth.write"];
    let apps = all_apps().expect("embedded registry must parse");
    let highlevel = apps
        .iter()
        .find(|app| app.id.as_str() == "highlevel")
        .expect("highlevel is in the catalog");
    assert_eq!(highlevel.connector, Connector::Api);
    assert_eq!(highlevel.client_registration, ClientRegistration::OwnApp);
    assert!(highlevel.revocation_url.is_none());
    let api = highlevel.api.as_ref().expect("highlevel has an [api] flow");
    assert!(api.serves_mcp);
    assert_eq!(api.token_request, ApiTokenRequest::FormPost);
    assert_eq!(api.token_response, ApiTokenResponse::Standard);
    assert!(api.revocation_url.is_none());
    assert_eq!(api.scopes, highlevel.scopes);

    let observed: serde_json::Value = serde_json::from_str(include_str!(
        "../../../crates/connect_vendor_mock/observations/highlevel/mcp_metadata.json"
    ))
    .expect("recorded metadata parses");
    let listed: HashSet<&str> = observed["protected_resource"]["scopes_supported"]
        .as_array()
        .expect("HighLevel lists its scopes")
        .iter()
        .map(|scope| scope.as_str().expect("scope is a string"))
        .collect();
    for scope in &api.scopes {
        assert!(
            listed.contains(scope.as_str()) || MARKETPLACE.contains(&scope.as_str()),
            "HighLevel doesn't list {scope}"
        );
        assert!(
            !REFUSED.contains(&scope.as_str()),
            "chooser refuses {scope}"
        );
    }
}

/// The gateway sends the user's token to the connection URL an admin pasted,
/// so it has to be the account's own MCP address plus one id, nothing else.
#[test]
fn zendesk_takes_only_the_accounts_own_connection_url() {
    let zendesk = all_apps()
        .unwrap()
        .iter()
        .find(|app| app.id.as_str() == "zendesk")
        .unwrap();
    assert_eq!(zendesk.tenant.as_ref().unwrap().byo, Some(Byo::Required));
    let url = "https://acme.zendesk.com/mcp/01M76TVG5Z88BAPP8TJFE9XEKM";
    for input in [url.to_owned(), format!(" {url}/ ")] {
        assert_eq!(zendesk.byo_url("acme", &input).as_deref(), Some(url));
    }
    for input in [
        "",
        "https://acme.zendesk.com/mcp",
        "https://acme.zendesk.com/mcp/",
        "https://other.zendesk.com/mcp/01M76TVG5Z88BAPP8TJFE9XEKM",
        "https://acme.zendesk.com.evil.com/mcp/01M76TVG5Z88BAPP8TJFE9XEKM",
        "https://acme.zendesk.com/mcp/a/b",
        "https://acme.zendesk.com/mcp/..",
        "https://acme.zendesk.com/mcp/a?x=1",
        "https://acme.zendesk.com/mcp/a#x",
        "https://acme.zendesk.com/mcp/a%2Fb",
        "http://acme.zendesk.com/mcp/01M76TVG5Z88BAPP8TJFE9XEKM",
    ] {
        assert_eq!(zendesk.byo_url("acme", input), None, "{input}");
    }
    let notion = all_apps()
        .unwrap()
        .iter()
        .find(|app| app.id.as_str() == "notion")
        .unwrap();
    assert_eq!(notion.byo_url("acme", "https://mcp.notion.com/mcp/x"), None);
}

/// Google's revoke removes everything the user granted the whole project,
/// every client in it; one consent must say which Google user it was.
#[test]
fn google_apps_revoke_the_whole_grant_and_name_the_user() {
    for app in all_apps()
        .unwrap()
        .iter()
        .filter(|app| app.revocation_url.as_deref() == Some("https://oauth2.googleapis.com/revoke"))
    {
        assert_eq!(app.revokes, Some(Revokes::Grant), "{}", app.id);
        let scopes = app.api.as_ref().map_or(&app.scopes, |api| &api.scopes);
        assert!(scopes.iter().any(|scope| scope == "openid"), "{}", app.id);
    }
}

/// GitHub revokes the one token Connect held, never the user's whole
/// authorization, which other consents share.
#[test]
fn github_revokes_only_its_own_token() {
    let apps = all_apps().unwrap();
    let github = apps.iter().find(|app| app.id.as_str() == "github").unwrap();
    assert_eq!(
        github.revocation_url.as_deref(),
        Some("https://api.github.com/applications/{client_id}/token")
    );
    assert_eq!(github.revokes, Some(Revokes::Token));
}

/// Workers-oauth-provider servers revoke a user's older grants to the same
/// client on every new consent; Connect isolates them per customer, which
/// only works for a client Connect registers itself.
#[test]
fn consent_revoking_apps_register_their_own_client() {
    let apps = all_apps().unwrap();
    let flagged: HashSet<_> = apps
        .iter()
        .filter(|app| app.consent_revokes.is_some())
        .map(|app| app.id.as_str())
        .collect();
    assert_eq!(
        flagged,
        HashSet::from(["canva", "cloudflare", "klaviyo", "paypal", "webflow"])
    );
    let known: Vec<_> = apps
        .iter()
        .filter(|app| app.consent_ends_older_grants())
        .map(|app| app.id.as_str())
        .collect();
    assert_eq!(known, ["cloudflare", "webflow"]);
    for app in apps.iter().filter(|app| app.consent_revokes.is_some()) {
        assert!(
            matches!(
                app.client_registration,
                ClientRegistration::Cimd | ClientRegistration::Dcr
            ),
            "{}",
            app.id
        );
    }
}

#[test]
fn an_api_key_needs_a_label_help_https_urls_and_a_real_prefix() {
    let valid = || ApiKeyAuth {
        label: "Vendor API key".to_owned(),
        help: "In Vendor: Settings, API keys.".to_owned(),
        settings_url: "https://vendor.example/settings/api".to_owned(),
        check_url: "https://api.vendor.example/v1/me".to_owned(),
        prefix: Some("vnd_".to_owned()),
    };
    assert!(valid().is_valid());
    assert!(
        ApiKeyAuth {
            prefix: None,
            ..valid()
        }
        .is_valid()
    );
    for invalid in [
        ApiKeyAuth {
            label: " ".to_owned(),
            ..valid()
        },
        ApiKeyAuth {
            help: String::new(),
            ..valid()
        },
        ApiKeyAuth {
            settings_url: "http://vendor.example/settings/api".to_owned(),
            ..valid()
        },
        ApiKeyAuth {
            settings_url: "Settings > API keys".to_owned(),
            ..valid()
        },
        ApiKeyAuth {
            check_url: "http://api.vendor.example/v1/me".to_owned(),
            ..valid()
        },
        ApiKeyAuth {
            prefix: Some(String::new()),
            ..valid()
        },
    ] {
        assert!(!invalid.is_valid(), "{invalid:?}");
    }
}

#[test]
fn granolas_api_takes_the_users_key_beside_its_mcp() {
    let apps = all_apps().expect("embedded registry must parse");
    let granola = apps
        .iter()
        .find(|app| app.id.as_str() == "granola")
        .unwrap();
    assert_eq!(granola.access, [Access::Mcp, Access::Api]);
    assert_eq!(granola.connector, Connector::VendorMcp);
    assert_eq!(granola.client_registration, ClientRegistration::Cimd);
    assert!(granola.api.is_none());
    let key = granola.api_key.as_ref().expect("granola has [api_key]");
    assert!(key.is_valid());
    assert_eq!(
        key.check_url,
        "https://public-api.granola.ai/v1/notes?page_size=1"
    );
    assert_eq!(key.prefix.as_deref(), Some("grn_"));
    // Every app with a key fits the rule the loader enforces.
    for app in apps.iter().filter(|app| app.api_key.is_some()) {
        assert!(app.api.is_none(), "{}", app.id.as_str());
        assert_eq!(app.connector, Connector::VendorMcp, "{}", app.id.as_str());
        assert_eq!(
            app.access,
            [Access::Mcp, Access::Api],
            "{}",
            app.id.as_str()
        );
    }
}

#[test]
fn an_api_key_fits_only_an_mcp_app_whose_api_has_no_oauth() {
    let apps = all_apps().unwrap();
    let granola = apps
        .iter()
        .find(|app| app.id.as_str() == "granola")
        .unwrap();
    let oauth_api = apps.iter().find_map(|app| app.api.clone()).unwrap();
    assert!(granola.api_key_is_valid());
    let fits = |edit: &dyn Fn(&mut App)| {
        let mut app = granola.clone();
        edit(&mut app);
        app.api_key_is_valid()
    };
    // Without a key there is nothing to fit.
    assert!(fits(&|app| app.api_key = None));
    type Edit<'a> = &'a dyn Fn(&mut App);
    let cases: [(&str, Edit); 6] = [
        ("access mcp only", &|app| app.access = vec![Access::Mcp]),
        ("an api connector", &|app| app.connector = Connector::Api),
        ("an [api] flow beside it", &|app| {
            app.api = Some(oauth_api.clone())
        }),
        ("a blank label", &|app| {
            app.api_key.as_mut().unwrap().label = " ".to_owned()
        }),
        ("an http check_url", &|app| {
            app.api_key.as_mut().unwrap().check_url = "http://vendor.example/v1/me".to_owned()
        }),
        ("an empty prefix", &|app| {
            app.api_key.as_mut().unwrap().prefix = Some(String::new())
        }),
    ];
    for (case, edit) in cases {
        assert!(!fits(edit), "{case}");
    }
}

/// Slack's registry swapped `search:read` for the granular Real-time Search
/// scopes (2026-12-05); grants from before hold `search:read`, which still
/// serves search through `search.messages`. They must stay current: a change
/// to the scopes binds new consents only.
#[test]
fn slack_grants_holding_search_read_cover_the_granular_search_scopes() {
    let apps = all_apps().expect("embedded registry must parse");
    let api = apps
        .iter()
        .find(|app| app.id.as_str() == "slack")
        .and_then(|app| app.api.as_ref())
        .expect("slack has an [api] flow");
    assert!(!api.scopes.iter().any(|scope| scope == "search:read"));
    let old_grant: Vec<String> = api
        .scopes
        .iter()
        .filter(|scope| !scope.starts_with("search:read."))
        .cloned()
        .chain(["search:read".to_owned()])
        .collect();
    assert!(api.scopes.iter().all(|scope| api.covers(&old_grant, scope)));
    let without_search: Vec<String> = old_grant
        .iter()
        .filter(|scope| *scope != "search:read")
        .cloned()
        .collect();
    assert!(!api.covers(&without_search, "search:read.public"));
}

#[test]
fn legacy_scopes_must_cover_scopes_the_flow_asks_for() {
    let api = |legacy: &str| -> ApiOAuth {
        toml::from_str(&format!(
            "authorization_url = \"https://vendor.example/authorize\"\n\
             token_url = \"https://vendor.example/token\"\n\
             token_request = \"form_post\"\n\
             scopes = [\"a.read\", \"b.read\"]\n\
             legacy_scopes = {legacy}\n"
        ))
        .expect("api parses")
    };
    assert!(api("{ all = [\"a.read\", \"b.read\"] }").legacy_scopes_are_valid());
    assert!(!api("{ all = [] }").legacy_scopes_are_valid());
    assert!(!api("{ all = [\"c.read\"] }").legacy_scopes_are_valid());
    assert!(!api("{ \"a.read\" = [\"b.read\"] }").legacy_scopes_are_valid());
    let covering = api("{ all = [\"a.read\"] }");
    assert!(covering.covers(&["all".to_owned()], "a.read"));
    assert!(!covering.covers(&["all".to_owned()], "b.read"));
    assert!(covering.covers(&["b.read".to_owned()], "b.read"));
}
