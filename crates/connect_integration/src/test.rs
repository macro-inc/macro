use url::Url;

use crate::acceptance::{
    asks_for_api_key, is_login_redirect, oauth_error_in_body, response_excerpt,
};

mod load_tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use crate::load::{Report, check_vendor_mcp, percentile};

    fn report(status: u16, latency_ms: f64) -> Report {
        Report {
            base_url: "https://connect.test/".to_owned(),
            user: "user-1".to_owned(),
            apps: vec!["google_drive".to_owned()],
            rps: 10.0,
            duration_secs: 1,
            sent: 1,
            counts_by_status: BTreeMap::from([(status, 1)]),
            latencies_ms: vec![latency_ms],
        }
    }

    #[test]
    fn nearest_rank_percentiles() {
        assert_eq!(percentile(&[], 99), None);
        assert_eq!(percentile(&[7.0], 50), Some(7.0));
        let descending: Vec<_> = (1..=100).rev().map(f64::from).collect();
        assert_eq!(percentile(&descending, 50), Some(50.0));
        assert_eq!(percentile(&descending, 95), Some(95.0));
        assert_eq!(percentile(&descending, 99), Some(99.0));
    }

    #[test]
    fn verdict_checks_errors_and_p99() {
        assert_eq!(report(200, 999.0).verdict(), Ok(()));
        assert!(report(200, 1000.0).verdict().is_err());
        assert!(report(500, 1.0).verdict().is_err());
        assert!(report(0, 1.0).verdict().is_err());
        assert_eq!(report(400, 1.0).verdict(), Ok(()));
    }

    #[test]
    fn vendor_mcp_needs_explicit_opt_in() {
        let registry = connect_registry::all_apps().unwrap();
        assert!(check_vendor_mcp(registry, &["google_drive".to_owned()], false).is_ok());
        assert!(check_vendor_mcp(registry, &["github".to_owned()], false).is_err());
        assert!(check_vendor_mcp(registry, &["github".to_owned()], true).is_ok());
    }

    #[test]
    fn json_report_shape() {
        assert_eq!(
            report(200, 12.0).json(),
            json!({
                "base_url": "https://connect.test/",
                "user": "user-1",
                "apps": ["google_drive"],
                "rps": 10.0,
                "duration_secs": 1,
                "sent": 1,
                "achieved_rps": 1.0,
                "counts_by_status": {"200": 1},
                "errors_5xx": 0,
                "p50_ms": 12.0,
                "p95_ms": 12.0,
                "p99_ms": 12.0,
                "max_ms": 12.0,
                "verdict": "LOAD PASS",
            })
        );
    }
}

#[test]
fn detects_oauth_errors_after_report_excerpt() {
    let body = format!("{}invalid_redirect_uri", "x".repeat(300));
    assert!(oauth_error_in_body(&body));
    assert!(!response_excerpt(&body).contains("invalid_redirect_uri"));
}

#[test]
fn redirect_to_error_is_not_a_login() {
    assert!(!is_login_redirect(
        &Url::parse("https://auth.vendor.test/oauth/error").unwrap()
    ));
    assert!(!is_login_redirect(
        &Url::parse("https://auth.vendor.test/oauth/unavailable").unwrap()
    ));
    assert!(!is_login_redirect(
        &Url::parse("https://accounts.vendor.test/oauth/authorize").unwrap()
    ));
    assert!(is_login_redirect(
        &Url::parse("https://auth.vendor.test/login").unwrap()
    ));
    assert!(is_login_redirect(
        &Url::parse("https://vendor.test/users/sign_in").unwrap()
    ));
    assert!(is_login_redirect(
        &Url::parse("https://vendor.test/oauth/chooselocation").unwrap()
    ));
}

mod live {
    use std::{
        io::{Read as _, Write as _},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    use serde_json::{Value, json};
    use zeroize::Zeroizing;

    use crate::{
        live::{
            API_READS, ApiUrl, AppReport, Config, GOING_LIVE, Outcome, READ_TOOLS, Read, Report,
            api_read_result, api_read_url, choose_read, clean, highlevel_read_url, live_apps,
            name_reads_only, pass_reason, read_tool, redact, refreshed, rfc3339, rpc_message, run,
        },
        run::customer_key,
    };

    fn report() -> Report {
        Report {
            base_url: "https://connect.test/".to_owned(),
            user: "user-1".to_owned(),
            checked_at: "2026-11-10T23:03:02Z".to_owned(),
            apps: vec![
                AppReport {
                    app: "github".to_owned(),
                    outcome: Outcome::Pass,
                    reason: "token refreshed, 40 tools, get_me ok".to_owned(),
                    refreshed: Some(true),
                    read: Some("get_me".to_owned()),
                    api_read: None,
                },
                AppReport {
                    app: "notion".to_owned(),
                    outcome: Outcome::Skip,
                    reason: "no connection: this user has not consented".to_owned(),
                    refreshed: None,
                    read: None,
                    api_read: None,
                },
                AppReport {
                    app: "linear".to_owned(),
                    outcome: Outcome::Fail,
                    reason: "token not due, tools/list: gateway answered 502 vendor_error"
                        .to_owned(),
                    refreshed: Some(false),
                    read: None,
                    api_read: None,
                },
            ],
        }
    }

    #[test]
    fn customer_key_comes_from_the_environment_only() {
        let key = |value: &str| Some(value.to_owned());
        assert_eq!(customer_key(key("ck_env")), key("ck_env"));
        assert_eq!(customer_key(None), None);
        assert_eq!(customer_key(key("")), None);
    }

    #[test]
    fn there_is_no_customer_key_flag() {
        use clap::Parser as _;
        assert!(
            crate::Args::try_parse_from([
                "connect_integration",
                "--base-url",
                "http://localhost",
                "--redirect-origin",
                "http://localhost:3000",
                "--customer-key",
                "ck_x"
            ])
            .is_err()
        );
    }

    /// Whether `app` is live, or pending with its live check ready.
    fn checked(registry: &[connect_registry::App], app: &str) -> bool {
        registry.iter().any(|registered| {
            registered.id.as_str() == app
                && (registered.status == connect_registry::Status::Live
                    || GOING_LIVE.contains(&app))
        })
    }

    #[test]
    fn read_table_names_live_apps_once_with_object_arguments() {
        let registry = connect_registry::all_apps().unwrap();
        for (index, tool) in READ_TOOLS.iter().enumerate() {
            assert!(
                checked(registry, tool.app),
                "{} is not a live app",
                tool.app
            );
            assert!(
                READ_TOOLS[..index]
                    .iter()
                    .all(|other| other.app != tool.app),
                "{} is listed twice",
                tool.app
            );
            assert!(
                serde_json::from_str::<Value>(tool.arguments)
                    .unwrap()
                    .is_object(),
                "{} arguments are not an object",
                tool.app
            );
        }
    }

    #[test]
    fn read_table_holds_only_read_tools() {
        for tool in READ_TOOLS {
            assert!(name_reads_only(tool.name), "{} may write", tool.name);
        }
        for name in [
            "create_base",
            "createJiraIssue",
            "slack_send_message",
            "notion-update-page",
            "delete_file",
            "edit_google_doc",
        ] {
            assert!(!name_reads_only(name), "{name} writes");
        }
    }

    #[test]
    fn read_tool_looks_up_by_app() {
        assert_eq!(read_tool("github").map(|tool| tool.name), Some("get_me"));
        assert_eq!(
            read_tool("google_drive").map(|tool| tool.arguments),
            Some(r#"{"pageSize": 1}"#)
        );
        assert!(read_tool("posthog").is_none());
        // Coda's free plan caps tool calls at 30 a week; see READ_TOOLS.
        assert!(read_tool("coda").is_none());
        assert!(read_tool("unknown-app").is_none());
    }

    /// Every live app whose exported token is for the vendor's own API, an
    /// API connector's or a user's key, has one read of it, and nothing else
    /// does.
    #[test]
    fn api_reads_cover_every_live_api_connector_once() {
        let registry = connect_registry::all_apps().unwrap();
        let live_api: Vec<_> = registry
            .iter()
            .filter(|app| {
                checked(registry, app.id.as_str())
                    && (app.connector == connect_registry::Connector::Api || app.api_key.is_some())
            })
            .map(|app| app.id.as_str())
            .collect();
        for app in &live_api {
            assert!(
                API_READS.iter().any(|entry| entry.app == *app),
                "{app} has no API read"
            );
        }
        for (index, entry) in API_READS.iter().enumerate() {
            assert!(
                live_api.contains(&entry.app),
                "{} is not a live API connector or a live app with [api_key]",
                entry.app
            );
            assert!(
                API_READS[..index]
                    .iter()
                    .all(|prior| prior.app != entry.app),
                "{} is listed twice",
                entry.app
            );
            assert_eq!(entry.slack_ok, entry.app == "slack");
            let registered = registry
                .iter()
                .find(|app| app.id.as_str() == entry.app)
                .unwrap();
            assert_eq!(
                entry.user_key,
                registered.api_key.is_some(),
                "{}: user_key is whether its export is the user's key",
                entry.app
            );
        }
    }

    /// A pending app on `GOING_LIVE` stays pending until its status flips,
    /// and then leaves the list; meanwhile both its entries are ready.
    #[test]
    fn going_live_apps_are_pending_with_their_checks_ready() {
        let registry = connect_registry::all_apps().unwrap();
        for app in GOING_LIVE {
            let registered = registry
                .iter()
                .find(|registered| registered.id.as_str() == *app)
                .unwrap_or_else(|| panic!("{app} is not in the registry"));
            assert_eq!(
                registered.status,
                connect_registry::Status::Pending,
                "{app} is live: remove it from GOING_LIVE"
            );
            assert!(read_tool(app).is_some(), "{app} has no read tool");
            if registered.connector == connect_registry::Connector::Api {
                assert!(
                    API_READS.iter().any(|entry| entry.app == *app),
                    "{app} has no API read"
                );
            }
        }
    }

    /// A JWT whose payload is `payload`, base64url without padding, unsigned.
    fn fake_jwt(payload: &Value) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let encode = |bytes: &[u8]| {
            let mut out = String::new();
            for chunk in bytes.chunks(3) {
                let n = chunk
                    .iter()
                    .enumerate()
                    .fold(0u32, |n, (i, byte)| n | u32::from(*byte) << (16 - 8 * i));
                for i in 0..=chunk.len() {
                    out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
                }
            }
            out
        };
        format!(
            "{}.{}.mock-signature",
            encode(br#"{"alg":"RS256","typ":"JWT"}"#),
            encode(payload.to_string().as_bytes())
        )
    }

    /// A Company token, from an agency user's consent, and a Location token,
    /// from a sub-account user's.
    fn highlevel_tokens() -> [String; 2] {
        [
            fake_jwt(&json!({
                "authClass": "Company",
                "authClassId": "mock-company-1",
                "oauthMeta": {"client": "mock-app-1"},
            })),
            fake_jwt(&json!({"authClass": "Location", "authClassId": "mock-location-1"})),
        ]
    }

    #[test]
    fn highlevel_reads_the_account_its_token_names() {
        // Encoded elsewhere (Python's base64.urlsafe_b64encode), unpadded.
        let location = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.eyJhdXRoQ2xhc3MiOiJMb2NhdGlvbiIsImF1dGhDbGFzc0lkIjoibW9jay1sb2NhdGlvbi0xIn0.sig";
        let company = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.eyJhdXRoQ2xhc3MiOiJDb21wYW55IiwiYXV0aENsYXNzSWQiOiJtb2NrLWNvbXBhbnktMSIsIm9hdXRoTWV0YSI6eyJjbGllbnQiOiJtb2NrLWFwcC0xIn19.sig";
        assert_eq!(
            highlevel_read_url(location).unwrap().as_str(),
            "https://services.leadconnectorhq.com/locations/mock-location-1"
        );
        assert_eq!(
            highlevel_read_url(company).unwrap().as_str(),
            "https://services.leadconnectorhq.com/oauth/installedLocations?companyId=mock-company-1&appId=mock-app-1&isInstalled=true"
        );
        let [company, location] = highlevel_tokens();
        assert_eq!(
            highlevel_read_url(&company).unwrap().path(),
            "/oauth/installedLocations"
        );
        assert_eq!(
            highlevel_read_url(&location).unwrap().path(),
            "/locations/mock-location-1"
        );
    }

    #[test]
    fn highlevel_refuses_a_token_that_names_no_account() {
        let unreadable =
            Err("api read: HighLevel's token is not a JWT naming its account".to_owned());
        for token in [
            String::new(),
            "mock-at-opaque".to_owned(),
            "a.b".to_owned(),
            "a.b.c.d".to_owned(),
            "eyJ.not*base64.sig".to_owned(),
            "eyJ.bm90IGpzb24.sig".to_owned(),
            fake_jwt(&json!({"authClass": "Agency", "authClassId": "mock-1"})),
            fake_jwt(&json!({"authClass": "Location"})),
            fake_jwt(&json!({"authClass": "Location", "authClassId": ""})),
            fake_jwt(&json!({"authClass": "Location", "authClassId": 7})),
            fake_jwt(&json!({"authClass": "Location", "authClassId": "../oauth/x"})),
            fake_jwt(&json!({"authClass": "Location", "authClassId": "a?b=c"})),
            fake_jwt(&json!({"authClass": "Company", "authClassId": "mock-company-1"})),
            fake_jwt(&json!({
                "authClass": "Company",
                "authClassId": "mock-company-1",
                "oauthMeta": {"client": "x&isInstalled=false"},
            })),
        ] {
            assert_eq!(highlevel_read_url(&token), unreadable, "{token}");
        }
    }

    #[test]
    fn api_reads_are_credential_free_https_list_requests() {
        let urls = API_READS.iter().flat_map(|entry| match entry.url {
            ApiUrl::Fixed(_) => vec![(entry, api_read_url(entry, "mock-token").unwrap())],
            ApiUrl::HighLevelToken => highlevel_tokens()
                .iter()
                .map(|token| (entry, api_read_url(entry, token).unwrap()))
                .collect(),
        });
        for (entry, url) in urls {
            assert!(
                entry
                    .headers
                    .iter()
                    .all(|header| entry.app == "highlevel" && *header == ("Version", "2021-07-28")),
                "{} sends an unreviewed header",
                entry.app
            );
            assert_eq!(url.scheme(), "https", "{}", entry.app);
            assert!(
                url.username().is_empty() && url.password().is_none(),
                "{} has URL credentials",
                entry.app
            );
            assert!(url.fragment().is_none(), "{} has a URL fragment", entry.app);
            assert!(
                matches!(
                    url.path(),
                    "/drive/v3/files"
                        | "/v2/conferenceRecords"
                        | "/tasks/v1/users/@me/lists"
                        | "/youtube/v3/channels"
                        | "/api/conversations.list"
                        | "/v1/notes"
                        | "/oauth/installedLocations"
                ) || url.path() == "/locations/mock-location-1",
                "{} has an unreviewed read path",
                entry.app
            );
            for (key, _) in url.query_pairs() {
                assert!(
                    matches!(
                        key.as_ref(),
                        "pageSize"
                            | "fields"
                            | "q"
                            | "maxResults"
                            | "part"
                            | "mine"
                            | "limit"
                            | "page_size"
                            | "companyId"
                            | "appId"
                            | "isInstalled"
                    ),
                    "{} has an unreviewed query parameter",
                    entry.app
                );
            }
        }
    }

    /// A Granola key's read is the API's check read: the registry's
    /// `check_url`, so the key the export hands out is the one Connect checked.
    #[test]
    fn a_keyed_apis_read_is_its_check_url() {
        for app in connect_registry::all_apps()
            .unwrap()
            .iter()
            .filter(|app| app.api_key.is_some())
        {
            let entry = API_READS
                .iter()
                .find(|entry| entry.app == app.id.as_str())
                .unwrap_or_else(|| panic!("{} has no API read", app.id.as_str()));
            let ApiUrl::Fixed(url) = entry.url else {
                panic!("{}: a keyed API's read is a fixed URL", entry.app);
            };
            assert_eq!(
                url,
                app.api_key.as_ref().unwrap().check_url,
                "{}",
                entry.app
            );
        }
    }

    #[test]
    fn api_read_accepts_only_200_json_and_slack_ok_true() {
        assert_eq!(api_read_result(200, r#"{"files":[]}"#, false), Ok(()));
        // Granola's page of notes.
        assert_eq!(
            api_read_result(
                200,
                r#"{"notes":[{"id":"not_1"}],"hasMore":false,"cursor":null}"#,
                false
            ),
            Ok(())
        );
        // Granola's refusal of anything but a working key: the status alone.
        assert_eq!(
            api_read_result(
                401,
                r#"{"code":"INVALID_API_KEY","message":"Invalid API key format"}"#,
                false
            ),
            Err("api read: 401".to_owned())
        );
        assert_eq!(
            api_read_result(403, r#"{"error":"forbidden"}"#, false),
            Err("api read: 403".to_owned())
        );
        assert_eq!(
            api_read_result(200, "not JSON", false),
            Err("api read: response is not JSON".to_owned())
        );
        assert_eq!(api_read_result(200, r#"{"ok":true}"#, true), Ok(()));
        assert_eq!(
            api_read_result(200, r#"{"ok":false,"error":"missing_scope"}"#, true),
            Err("api read: Slack returned ok=false (missing_scope)".to_owned())
        );
        assert_eq!(
            api_read_result(200, r#"{"ok":false,"error":"token_revoked"}"#, true),
            Err("api read: Slack returned ok=false (token_revoked)".to_owned())
        );
        // Anything that isn't a plain error code stays out of the report.
        for body in [
            r#"{"ok":false}"#,
            r#"{"ok":false,"error":"xoxp-1-secret"}"#,
            r#"{"ok":false,"error":"Bad Token xoxp"}"#,
            r#"{"ok":false,"error":{"token":"x"}}"#,
        ] {
            assert_eq!(
                api_read_result(200, body, true),
                Err("api read: Slack returned ok=false".to_owned())
            );
        }
    }

    #[test]
    fn pass_reason_appends_api_host_only_when_read() {
        assert_eq!(
            pass_reason("token refreshed", 2, "list_recent_files ok", None),
            "token refreshed, 2 tools, list_recent_files ok"
        );
        assert_eq!(
            pass_reason(
                "token refreshed",
                2,
                "list_recent_files ok",
                Some("www.googleapis.com ok")
            ),
            "token refreshed, 2 tools, list_recent_files ok, api www.googleapis.com ok"
        );
    }

    #[test]
    fn chooses_the_table_tool_when_the_server_lists_it() {
        let tools = [
            json!({"name": "create_issue"}),
            json!({"name": "get_me", "inputSchema": {"type": "object", "properties": {}}}),
        ];
        assert_eq!(
            choose_read("github", &tools),
            Read::Tool {
                name: "get_me",
                arguments: json!({}),
            }
        );
        let drive = [json!({
            "name": "list_recent_files",
            "annotations": {"readOnlyHint": true, "destructiveHint": false},
            "inputSchema": {"type": "object", "properties": {"pageSize": {"type": "integer"}}},
        })];
        assert_eq!(
            choose_read("google_drive", &drive),
            Read::Tool {
                name: "list_recent_files",
                arguments: json!({"pageSize": 1}),
            }
        );
    }

    #[test]
    fn falls_back_to_tools_list_when_the_table_does_not_fit() {
        let list_only = |app: &str, tools: &[Value]| match choose_read(app, tools) {
            Read::ListOnly(why) => why,
            Read::Tool { name, .. } => panic!("chose {name}"),
        };
        assert_eq!(list_only("posthog", &[]), "no read tool in the table");
        assert_eq!(
            list_only("github", &[json!({"name": "get_user"})]),
            "the table's get_me is not in tools/list"
        );
        for annotations in [
            json!({"readOnlyHint": false}),
            json!({"readOnlyHint": true, "destructiveHint": true}),
        ] {
            assert_eq!(
                list_only(
                    "github",
                    &[json!({"name": "get_me", "annotations": annotations})]
                ),
                "the server does not mark get_me read-only"
            );
        }
        assert_eq!(
            list_only(
                "github",
                &[json!({"name": "get_me", "inputSchema": {"required": ["login"]}})]
            ),
            "get_me now requires login"
        );
        assert_eq!(
            list_only(
                "slack",
                &[json!({
                    "name": "list_channels",
                    "inputSchema": {"properties": {"cursor": {"type": "string"}}},
                })]
            ),
            "list_channels no longer takes limit"
        );
    }

    #[test]
    fn text_report_has_a_line_per_app_a_summary_and_a_loud_skip() {
        assert_eq!(
            report().text(),
            "PASS github: token refreshed, 40 tools, get_me ok\n\
             SKIP notion: no connection: this user has not consented\n\
             FAIL linear: token not due, tools/list: gateway answered 502 vendor_error\n\
             SUMMARY pass=1 fail=1 skip=1\n\
             WARNING: 1 app(s) NOT FULLY CHECKED, consent missing: notion\n"
        );
    }

    #[test]
    fn json_report_keeps_the_contract_shape() {
        assert_eq!(
            report().json(),
            json!({
                "base_url": "https://connect.test/",
                "user": "user-1",
                "checked_at": "2026-11-10T23:03:02Z",
                "apps": [
                    {
                        "app": "github",
                        "result": "pass",
                        "reason": "token refreshed, 40 tools, get_me ok",
                        "refreshed": true,
                        "read": "get_me",
                    },
                    {
                        "app": "notion",
                        "result": "skip",
                        "reason": "no connection: this user has not consented",
                        "refreshed": null,
                        "read": null,
                    },
                    {
                        "app": "linear",
                        "result": "fail",
                        "reason": "token not due, tools/list: gateway answered 502 vendor_error",
                        "refreshed": false,
                        "read": null,
                    },
                ],
                "pass": 1,
                "fail": 1,
                "skip": 1,
            })
        );
    }

    #[test]
    fn json_report_includes_api_read_when_it_passed() {
        let mut report = report();
        report.apps[0].api_read = Some("www.googleapis.com ok".to_owned());
        assert_eq!(
            report.json()["apps"][0]["api_read"],
            "www.googleapis.com ok"
        );
        assert!(report.json()["apps"][1].get("api_read").is_none());
    }

    #[test]
    fn exits_1_on_any_fail_and_0_on_skips() {
        let mut report = report();
        assert_eq!(report.exit_status(), 1);
        report.apps.retain(|app| app.outcome != Outcome::Fail);
        assert_eq!(report.exit_status(), 0);
        report.apps.clear();
        assert_eq!(report.exit_status(), 0);
    }

    #[test]
    fn formats_epoch_seconds_as_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_794_351_782), "2026-11-10T23:03:02Z");
        assert_eq!(rfc3339(4_102_444_799), "2099-12-31T23:59:59Z");
    }

    #[test]
    fn redacts_known_secrets_and_anything_token_shaped() {
        let key = "ck_018f3c2e-0000-7000-8000-000000000000_synthetic";
        for (text, expected) in [
            (format!("key {key} rejected"), "key [REDACTED] rejected"),
            ("short-known was echoed".to_owned(), "[REDACTED] was echoed"),
            (
                "Authorization: Bearer mock-opaque was rejected".to_owned(),
                "Authorization: Bearer [REDACTED] was rejected",
            ),
            (
                r#"{"access_token": "abcdefgh", "expires_in": 3600}"#.to_owned(),
                r#"{"access_token": "[REDACTED]", "expires_in": 3600}"#,
            ),
            (
                "refresh_token=abcdefgh&grant_type=refresh_token".to_owned(),
                "refresh_token=[REDACTED]&grant_type=refresh_token",
            ),
            (
                "token mock-at-github-0001 expired".to_owned(),
                "token [REDACTED] expired",
            ),
            (
                "got eyJhbGciOiJub25lIn0.eyJzdWIiOiJtb2NrIn0.c2ln back".to_owned(),
                "got [REDACTED] back",
            ),
            (
                "opaque 0123456789abcdef0123456789abcdef here".to_owned(),
                "opaque [REDACTED] here",
            ),
        ] {
            assert_eq!(redact(&text, &[key, "short-known", ""]), expected);
        }
    }

    #[test]
    fn redaction_leaves_plain_reasons_alone() {
        for text in [
            "token refreshed, 40 tools, get_me ok",
            "token not due, 12 tools, tools/list counts as the read (no read tool in the table)",
            "token export: connection needs reauthorization",
            "tools/call: JSON-RPC error -32602",
            "initialize: gateway answered 409 Conflict needs_reauth",
            "clickup_get_workspace_hierarchy answered isError",
        ] {
            assert_eq!(redact(text, &["ck_unused_key"]), text);
        }
    }

    #[test]
    fn clean_reasons_are_one_line_redacted_and_at_most_200_chars() {
        let cleaned = clean(
            &format!("first\n  second\tmock-at-secret-0001 {}", "é".repeat(400)),
            &[],
        );
        assert!(cleaned.starts_with("first second [REDACTED] é"));
        assert_eq!(cleaned.chars().count(), 200);
        // A secret straddling the cut is redacted before the cut, not sliced.
        let straddling = clean(&format!("{} mock-at-secret-0001", "x ".repeat(95)), &[]);
        assert!(!straddling.contains("mock-at"));
    }

    #[test]
    fn refresh_is_a_moved_expiry_and_unknown_without_a_before() {
        assert_eq!(refreshed(Some(Some(100)), Some(3_700)), Some(true));
        assert_eq!(refreshed(Some(Some(100)), Some(100)), Some(false));
        assert_eq!(refreshed(Some(None), None), Some(false));
        assert_eq!(refreshed(Some(None), Some(100)), Some(true));
        assert_eq!(refreshed(None, Some(100)), None);
    }

    #[test]
    fn reads_the_rpc_response_from_json_or_an_event_stream() {
        let answer = json!({"jsonrpc": "2.0", "id": 2, "result": {"tools": []}});
        assert_eq!(
            rpc_message("application/json; charset=utf-8", &answer.to_string(), 2).unwrap(),
            answer
        );
        let stream = format!(
            ": ping\r\n\r\nevent: message\r\ndata: {}\r\n\r\nevent: message\r\ndata: {answer}\r\n\r\n",
            json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {}})
        );
        assert_eq!(
            rpc_message("text/event-stream", &stream, 2).unwrap(),
            answer
        );
        assert_eq!(
            rpc_message("text/event-stream", &stream, 3).unwrap_err(),
            "event stream has no response to request 3"
        );
        assert_eq!(
            rpc_message("application/json", &answer.to_string(), 3).unwrap_err(),
            "response does not answer request 3"
        );
        assert!(
            rpc_message("text/html", "<html>", 1)
                .unwrap_err()
                .starts_with("response is not JSON")
        );
    }

    #[test]
    fn live_apps_are_the_named_ones_or_every_live_app() {
        let registry = connect_registry::all_apps().unwrap();
        let every = live_apps(registry, &[]).unwrap();
        assert!(every.contains(&"notion".to_owned()));
        assert_eq!(
            every.len(),
            registry
                .iter()
                .filter(|app| app.status == connect_registry::Status::Live)
                .count()
        );
        let named = ["linear", "notion", "linear"].map(str::to_owned);
        assert_eq!(live_apps(registry, &named).unwrap(), ["linear", "notion"]);
        assert_eq!(
            live_apps(registry, &["no-such-app".to_owned()]).unwrap_err(),
            "--app no-such-app: not a live app in the registry"
        );
    }

    const USER: &str = "live-check-user";
    const KEY: &str = "ck_synthetic-live-check-key";

    /// What the stand-in Connect answers: status, extra headers, body.
    type Answer = (u16, Vec<(&'static str, String)>, String);

    /// A stand-in Connect on 127.0.0.1: the three client routes and an MCP
    /// gateway, with one user. Returns its origin and the requests it saw.
    fn connect_stand_in() -> (url::Url, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}/", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                let (head, body) = loop {
                    let read = stream.read(&mut chunk).unwrap();
                    request.extend_from_slice(&chunk[..read]);
                    let text = String::from_utf8_lossy(&request);
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if body.len() >= length {
                            break (head.to_owned(), body.to_owned());
                        }
                    }
                    assert!(read > 0, "request ended early");
                };
                let request_line = head.lines().next().unwrap().to_owned();
                let authorized = head
                    .lines()
                    .any(|line| line.eq_ignore_ascii_case(&format!("authorization: Bearer {KEY}")));
                let (status, headers, body) = if authorized {
                    answer(&request_line, &body, &log)
                } else {
                    (401, vec![], json!({"error": "unauthorized"}).to_string())
                };
                let mut response = format!(
                    "HTTP/1.1 {status} Stand-in\r\nconnection: close\r\ncontent-length: {}\r\n",
                    body.len()
                );
                for (name, value) in headers {
                    response.push_str(&format!("{name}: {value}\r\n"));
                }
                response.push_str("\r\n");
                response.push_str(&body);
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        (url::Url::parse(&origin).unwrap(), seen)
    }

    fn json_answer(status: u16, body: Value) -> Answer {
        (
            status,
            vec![("content-type", "application/json".to_owned())],
            body.to_string(),
        )
    }

    fn answer(request_line: &str, body: &str, log: &Mutex<Vec<String>>) -> Answer {
        let mut parts = request_line.split(' ');
        let (method, path) = (parts.next().unwrap(), parts.next().unwrap());
        let connection = |app: &str, status: &str| {
            json!({
                "appId": app, "status": status, "scopes": [],
                "createdAt": "2026-11-01T00:00:00Z",
            })
        };
        let listed = |app: &str, expires_at: Value| {
            json!({
                "externalUserId": USER, "appId": app, "status": "active", "scopes": [],
                "createdAt": "2026-11-01T00:00:00Z", "updatedAt": "2026-11-01T00:00:00Z",
                "accessTokenExpiresAt": expires_at,
            })
        };
        let user = format!("/v1/users/{USER}");
        if method == "GET" && path == format!("{user}/connections") {
            // Connected before Granola took the user's API key: its export
            // answers 409 needs_reauth, though the MCP works.
            let mut keyless_granola = connection("granola", "active");
            keyless_granola["access"] = json!(["mcp"]);
            return json_answer(
                200,
                json!([
                    connection("github", "active"),
                    connection("linear", "active"),
                    connection("posthog", "active"),
                    connection("todoist", "active"),
                    connection("notion", "needs_reauth"),
                    keyless_granola,
                ]),
            );
        }
        if method == "GET" && path.starts_with("/v1/connections?") {
            let mut other_user = listed("github", json!("2030-01-01T00:00:00Z"));
            other_user["externalUserId"] = json!("someone-else");
            return json_answer(
                200,
                json!({
                    "items": [
                        other_user,
                        listed("github", json!("2026-11-10T00:00:00Z")),
                        listed("linear", json!("2026-11-11T00:00:00Z")),
                        listed("posthog", Value::Null),
                    ],
                    "nextCursor": null,
                }),
            );
        }
        if let Some(app) = path
            .strip_prefix(&format!("{user}/connections/"))
            .and_then(|rest| rest.strip_suffix("/token"))
        {
            return match app {
                // Due: the export refreshes it, so the expiry moves.
                "github" => json_answer(
                    200,
                    json!({"accessToken": "mock-at-github-0001", "expiresAt": "2026-11-11T01:00:00Z"}),
                ),
                "linear" => json_answer(
                    200,
                    json!({"accessToken": "mock-at-linear-0001", "expiresAt": "2026-11-11T00:00:00Z"}),
                ),
                "posthog" => json_answer(
                    200,
                    json!({"accessToken": "mock-at-posthog-0001", "expiresAt": null}),
                ),
                // The vendor refused the refresh.
                _ => json_answer(409, json!({"error": "needs_reauth"})),
            };
        }
        let Some(app) = path.strip_prefix(&format!("{user}/mcp/")) else {
            return json_answer(404, json!({"error": "not_found"}));
        };
        if method == "DELETE" {
            log.lock().unwrap().push(format!("{app} DELETE"));
            return (200, vec![], String::new());
        }
        let message: Value = serde_json::from_str(body).unwrap();
        let rpc_method = message["method"].as_str().unwrap();
        let call = format!("{app} {rpc_method}");
        let first = !log.lock().unwrap().contains(&call);
        log.lock().unwrap().push(call);
        // PostHog's stand-in limits its first tools/list, as Zendesk did to
        // dev's check on 2026-11-12: a wait and one retry get through.
        if first && (app, rpc_method) == ("posthog", "tools/list") {
            let mut limited = json_answer(429, json!({"error": "rate_limited"}));
            limited.1.push(("retry-after", "0".to_owned()));
            return limited;
        }
        let result =
            |result: Value| json!({"jsonrpc": "2.0", "id": message["id"], "result": result});
        match (app, rpc_method) {
            (_, "initialize") => {
                let mut answer = json_answer(
                    200,
                    result(json!({
                        "protocolVersion": "2025-06-18", "capabilities": {},
                        "serverInfo": {"name": "stand-in", "version": "0"},
                    })),
                );
                // PostHog's stand-in is stateless: no session to end.
                if app != "posthog" {
                    answer.1.push(("mcp-session-id", format!("session-{app}")));
                }
                answer
            }
            (_, "notifications/initialized") => (202, vec![], String::new()),
            // GitHub's stand-in answers as an event stream, in two pages.
            ("github", "tools/list") => {
                let page = if message["params"]["cursor"] == "page-2" {
                    json!({"tools": [{"name": "get_me", "annotations": {"readOnlyHint": true}}]})
                } else {
                    json!({"tools": [{"name": "create_issue"}], "nextCursor": "page-2"})
                };
                (
                    200,
                    vec![("content-type", "text/event-stream".to_owned())],
                    format!("event: message\ndata: {}\n\n", result(page)),
                )
            }
            ("github", "tools/call") => {
                assert_eq!(
                    message["params"],
                    json!({"name": "get_me", "arguments": {}})
                );
                json_answer(
                    200,
                    result(json!({"content": [{"type": "text", "text": "synthetic"}]})),
                )
            }
            ("linear", "tools/list") => {
                json_answer(200, result(json!({"tools": [{"name": "list_teams"}]})))
            }
            // The vendor echoes the token it was sent; none of its text reaches
            // the reason.
            ("linear", "tools/call") => json_answer(
                200,
                result(json!({
                    "isError": true,
                    "content": [{"type": "text", "text": "mock-at-linear-0001 was\nrejected"}],
                })),
            ),
            ("posthog", "tools/list") => {
                json_answer(200, result(json!({"tools": [{"name": "query"}]})))
            }
            ("granola", "tools/list") => json_answer(
                200,
                result(json!({"tools": [{"name": "list_meetings"}, {"name": "get_meetings"}]})),
            ),
            _ => json_answer(404, json!({"error": "not_found", "app_id": app})),
        }
    }

    #[tokio::test]
    async fn live_check_reads_through_a_stand_in_connect() {
        let (base, seen) = connect_stand_in();
        let config = Config {
            base: base.clone(),
            customer_key: Zeroizing::new(KEY.to_owned()),
            user: USER.to_owned(),
            apps: [
                "github", "linear", "posthog", "todoist", "notion", "slack", "granola",
            ]
            .map(str::to_owned)
            .to_vec(),
        };
        let report = run(&config).await.unwrap();
        let rows: Vec<_> = report
            .apps
            .iter()
            .map(|app| {
                (
                    app.app.as_str(),
                    app.outcome,
                    app.reason.as_str(),
                    app.refreshed,
                    app.read.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "github",
                    Outcome::Pass,
                    "token refreshed, 2 tools, get_me ok",
                    Some(true),
                    Some("get_me"),
                ),
                (
                    "linear",
                    Outcome::Fail,
                    "token not due, list_teams answered isError",
                    Some(false),
                    None,
                ),
                (
                    "posthog",
                    Outcome::Pass,
                    "token not due, 1 tools, tools/list counts as the read (no read tool in the table)",
                    Some(false),
                    Some("tools/list"),
                ),
                (
                    "todoist",
                    Outcome::Fail,
                    "token export: connection needs reauthorization",
                    None,
                    None,
                ),
                // Dead before the run, as netlify sat for days on 2026-11-13..19
                // while datadog's death mid-run was a FAIL: one state, one outcome.
                (
                    "notion",
                    Outcome::Fail,
                    "needs_reauth: the grant ended before this run; consent again",
                    None,
                    None,
                ),
                (
                    "slack",
                    Outcome::Skip,
                    "no connection: this user has not consented",
                    None,
                    None,
                ),
                // Keyless: no export, the MCP read alone, and a gap, not a FAIL.
                (
                    "granola",
                    Outcome::Skip,
                    "no API key: connected MCP-only, consent again with a key; mcp 2 tools, tools/list counts as the read (no read tool in the table)",
                    None,
                    Some("tools/list"),
                ),
            ]
        );
        assert_eq!(report.base_url, base.as_str());
        assert_eq!(report.user, USER);
        assert_eq!(report.exit_status(), 1);
        let output = format!("{}{}", report.text(), report.json());
        assert!(!output.contains("mock-at-") && !output.contains(KEY));
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "github initialize",
                "github notifications/initialized",
                "github tools/list",
                "github tools/list",
                "github tools/call",
                "github DELETE",
                "linear initialize",
                "linear notifications/initialized",
                "linear tools/list",
                "linear tools/call",
                "linear DELETE",
                "posthog initialize",
                "posthog notifications/initialized",
                "posthog tools/list",
                "posthog tools/list",
                "granola initialize",
                "granola notifications/initialized",
                "granola tools/list",
                "granola DELETE",
            ]
        );
    }

    #[tokio::test]
    async fn live_check_fails_every_app_when_connect_rejects_the_key() {
        let (base, seen) = connect_stand_in();
        let config = Config {
            base,
            customer_key: Zeroizing::new("ck_synthetic-wrong-key".to_owned()),
            user: USER.to_owned(),
            apps: vec!["github".to_owned(), "linear".to_owned()],
        };
        let report = run(&config).await.unwrap();
        assert_eq!(report.apps.len(), 2);
        for app in &report.apps {
            assert_eq!(app.outcome, Outcome::Fail);
            assert_eq!(app.reason, "connections: customer key was rejected");
        }
        assert_eq!(report.exit_status(), 1);
        assert!(seen.lock().unwrap().is_empty());
    }
}

#[test]
fn the_api_key_page_is_a_form_asking_for_api_key() {
    assert!(asks_for_api_key(
        r#"<form method=post><input name=api_key type=password></form>"#
    ));
    assert!(asks_for_api_key(
        r#"<form method="post"><input name="api_key"></form>"#
    ));
    assert!(!asks_for_api_key(
        r#"<form method=post><input name=tenant></form>"#
    ));
    assert!(!asks_for_api_key("api_key"));
}
