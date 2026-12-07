use std::collections::{BTreeMap, BTreeSet};

use connector_core::model::{
    Account, AccountId, ConnectTarget, Connection, ConnectionId, ProviderId, SessionId, Status,
};
use connector_core::provider_def::ProviderDef;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use url::Url;

use super::check::{
    AppReport, CheckReport, Outcome, READ_TOOLS, REST_READS, Read, choose_read, name_reads_only,
    rest_request, targets,
};
use super::connect::{Landing, landing, target};
use super::proxy_uri;

fn report() -> CheckReport {
    CheckReport::new(
        "http://localhost:8080/".into(),
        "macro|checker@example.com".into(),
        "2026-12-06T23:03:02Z".into(),
        vec![
            AppReport {
                app: "github-mcp".into(),
                result: Outcome::Pass,
                reason: "40 tools, get_me ok".into(),
                refreshed: None,
                read: Some("get_me".into()),
                connection: Some("c1".into()),
            },
            AppReport {
                app: "notion".into(),
                result: Outcome::Skip,
                reason: "no connection: this user has not consented".into(),
                refreshed: None,
                read: None,
                connection: None,
            },
            AppReport {
                app: "slack".into(),
                result: Outcome::Fail,
                reason: "needs_reauth: the user must reconnect".into(),
                refreshed: None,
                read: None,
                connection: Some("c3".into()),
            },
        ],
    )
}

/// The shape the operator's scheduler parses (Connect's `docs/testing.md`, "The
/// `--json` report"), plus `connection`.
#[test]
fn the_json_report_has_connects_shape() {
    let got = serde_json::to_value(report()).expect("json");
    assert_eq!(
        got,
        json!({
            "base_url": "http://localhost:8080/",
            "user": "macro|checker@example.com",
            "checked_at": "2026-12-06T23:03:02Z",
            "apps": [
                {"app": "github-mcp", "result": "pass", "reason": "40 tools, get_me ok", "refreshed": null, "read": "get_me", "connection": "c1"},
                {"app": "notion", "result": "skip", "reason": "no connection: this user has not consented", "refreshed": null, "read": null},
                {"app": "slack", "result": "fail", "reason": "needs_reauth: the user must reconnect", "refreshed": null, "read": null, "connection": "c3"}
            ],
            "pass": 1,
            "fail": 1,
            "skip": 1
        })
    );
}

#[test]
fn the_line_report_is_one_line_per_app_and_a_summary() {
    assert_eq!(
        report().lines(),
        "PASS github-mcp: 40 tools, get_me ok\n\
         SKIP notion: no connection: this user has not consented\n\
         FAIL slack: needs_reauth: the user must reconnect\n\
         SUMMARY pass=1 fail=1 skip=1\n"
    );
}

#[test]
fn names_with_a_write_verb_are_not_reads() {
    for name in [
        "get_me",
        "list_labels",
        "find-projects",
        "atlassianUserInfo",
        "sites_list",
    ] {
        assert!(name_reads_only(name), "{name}");
    }
    for name in [
        "create_issue",
        "createJiraIssue",
        "send-message",
        "update",
        "DELETE_ROW",
    ] {
        assert!(!name_reads_only(name), "{name}");
    }
    for entry in READ_TOOLS {
        assert!(
            name_reads_only(entry.name),
            "{}: {}",
            entry.provider,
            entry.name
        );
    }
}

#[test]
fn the_tables_read_is_chosen_only_when_the_server_agrees() {
    let get_me = json!({"name": "get_me", "inputSchema": {"type": "object", "properties": {}}});
    assert!(matches!(
        choose_read("github-mcp", std::slice::from_ref(&get_me)),
        Read::Tool { name: "get_me", .. }
    ));
    assert!(matches!(choose_read("github-mcp", &[]), Read::ListOnly(_)));
    assert!(matches!(
        choose_read("unknown", &[get_me]),
        Read::ListOnly(_)
    ));
    let writes = json!({"name": "get_me", "annotations": {"readOnlyHint": false}});
    assert!(matches!(
        choose_read("github-mcp", &[writes]),
        Read::ListOnly(_)
    ));
    let needs = json!({"name": "get_me", "inputSchema": {"required": ["owner"]}});
    assert_eq!(
        choose_read("github-mcp", &[needs]),
        Read::ListOnly("get_me now requires owner".into())
    );
    let renamed =
        json!({"name": "list_dataset_ids", "inputSchema": {"properties": {"project": {}}}});
    assert!(matches!(
        choose_read("google-bigquery-mcp", &[renamed]),
        Read::ListOnly(r) if r.contains("no longer takes")
    ));
}

/// Each definition's `api`, through its alias when it inherits one.
fn apis() -> BTreeMap<String, bool> {
    let defs: Vec<ProviderDef> = connector_defs::definitions().expect("definitions");
    let by_id: BTreeMap<String, &ProviderDef> = defs.iter().map(|d| (d.id.0.clone(), d)).collect();
    let is_mcp = |def: &ProviderDef| -> bool {
        let api = def.api.as_ref().or_else(|| {
            def.alias
                .as_ref()
                .and_then(|p| by_id.get(&p.0)?.api.as_ref())
        });
        api.is_some_and(|a| a.mcp_endpoint.is_some())
    };
    defs.iter().map(|d| (d.id.0.clone(), is_mcp(d))).collect()
}

/// Every API definition is read by `check`, and every table entry names a
/// definition of the right kind.
#[test]
fn the_tables_cover_every_api_definition_and_name_only_definitions() {
    let apis = apis();
    let rest: BTreeSet<&str> = REST_READS.iter().map(|r| r.provider).collect();
    for (id, is_mcp) in &apis {
        if !is_mcp {
            assert!(
                rest.contains(id.as_str()),
                "{id}: an API definition with no REST read"
            );
        }
    }
    for read in REST_READS {
        assert_eq!(apis.get(read.provider), Some(&false), "{}", read.provider);
        assert!(rest_request(read).is_ok(), "{}", read.provider);
    }
    for tool in READ_TOOLS {
        assert_eq!(apis.get(tool.provider), Some(&true), "{}", tool.provider);
    }
}

fn connection(id: &str, provider: &str) -> Connection {
    Connection {
        id: ConnectionId(id.into()),
        user: MacroUserIdStr::try_from_email("ada@example.com").expect("a user"),
        provider: ProviderId(provider.into()),
        account: Account {
            id: AccountId("a".into()),
            label: "a".into(),
        },
        scopes: vec![],
        status: Status::Active,
    }
}

#[test]
fn targets_are_every_connection_or_each_named_apps() {
    let all = [
        connection("c2", "slack"),
        connection("c1", "github-mcp"),
        connection("c3", "slack"),
    ];
    let ids = |t: Vec<(ProviderId, Option<&Connection>)>| -> Vec<(String, Option<String>)> {
        t.into_iter()
            .map(|(p, c)| (p.0, c.map(|c| c.id.0.clone())))
            .collect()
    };
    assert_eq!(
        ids(targets(&all, &[])),
        [
            ("github-mcp".into(), Some("c1".into())),
            ("slack".into(), Some("c2".into())),
            ("slack".into(), Some("c3".into())),
        ]
    );
    assert_eq!(
        ids(targets(&all, &["notion".into(), "slack".into()])),
        [
            ("notion".into(), None),
            ("slack".into(), Some("c2".into())),
            ("slack".into(), Some("c3".into())),
        ]
    );
}

#[test]
fn a_landing_is_read_for_its_session_only() {
    let session = SessionId("s1".into());
    let query = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    assert_eq!(
        landing(&query(&[("session", "s1"), ("confirm", "k")]), &session).expect("lands"),
        Landing::Confirm("k".into())
    );
    assert_eq!(
        landing(&query(&[("session", "s1")]), &session).expect("lands"),
        Landing::Ended
    );
    assert!(landing(&query(&[("session", "s2"), ("confirm", "k")]), &session).is_err());
    assert!(landing(&query(&[("confirm", "k")]), &session).is_err());
}

#[test]
fn a_target_is_an_mcp_server_by_url_else_a_provider() {
    assert_eq!(
        target("https://mcp.example.com/mcp"),
        ConnectTarget::McpServer(Url::parse("https://mcp.example.com/mcp").expect("a URL"))
    );
    assert_eq!(
        target("github-mcp"),
        ConnectTarget::Provider(ProviderId("github-mcp".into()))
    );
}

#[test]
fn a_base_url_override_makes_the_uri_absolute() {
    assert_eq!(proxy_uri("/v1/x?q=1", None).expect("a uri"), "/v1/x?q=1");
    let base = Url::parse("https://meet.googleapis.com/").expect("a URL");
    assert_eq!(
        proxy_uri("/v2/conferenceRecords", Some(&base)).expect("a uri"),
        "https://meet.googleapis.com/v2/conferenceRecords"
    );
}

#[test]
fn confirm_takes_a_code_that_starts_with_a_hyphen() {
    #[derive(clap::Parser)]
    struct Cli {
        #[command(flatten)]
        args: super::connect::ConfirmArgs,
    }
    let parsed = <Cli as clap::Parser>::try_parse_from(["confirm", "fwd.x.1.sess_a", "-Lcode"]);
    assert!(parsed.is_ok(), "{:?}", parsed.err());
}
