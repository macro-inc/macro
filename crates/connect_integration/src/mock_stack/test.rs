use super::*;

#[test]
fn selection_follows_profile() {
    let profile = load_profile(&profiles_dir().join("github.toml")).expect("profile");
    let app = all_apps()
        .expect("registry")
        .iter()
        .find(|app| app.id.as_str() == "github")
        .expect("github");
    let selected = scenarios(&profile, app);
    assert!(selected.contains(&Scenario::Connect));
    assert!(selected.contains(&Scenario::Revoked));
    assert_eq!(
        selected.contains(&Scenario::Refresh),
        profile.token.refresh != Refresh::None
            && profile.token.access_token_lifetime_seconds.is_some()
    );
    assert!(!selected.contains(&Scenario::DeadRefresh));

    let profile = load_profile(&profiles_dir().join("airtable.toml")).expect("profile");
    let app = all_apps()
        .expect("registry")
        .iter()
        .find(|app| app.id.as_str() == "airtable")
        .expect("airtable");
    let selected = scenarios(&profile, app);
    assert!(selected.contains(&Scenario::Refresh));
    assert!(selected.contains(&Scenario::DeadRefresh));
    assert!(selected.contains(&Scenario::VendorDown));
}

#[test]
fn reads_follow_the_connector() {
    let profile =
        |app: &str| load_profile(&profiles_dir().join(format!("{app}.toml"))).expect("profile");
    assert_eq!(mock_read(&profile("github"), "github").0, "mock_search");
    assert_eq!(
        mock_read(&profile("google_drive"), "google_drive"),
        ("get_file_metadata", json!({"fileId":"mock-doc-1"}))
    );
    assert_eq!(
        mock_read(&profile("autodesk"), "autodesk"),
        ("list_hubs", json!({}))
    );
}

#[test]
fn url_checks_compare_origin_and_path() {
    let right = Url::parse("http://127.0.0.1:1234/oauth/authorize?state=x").expect("URL");
    assert!(starts_at(&right, "http://127.0.0.1:1234/oauth/authorize"));
    assert!(!starts_at(&right, "http://127.0.0.1:4321/oauth/authorize"));
    assert!(!starts_at(&right, "http://127.0.0.1:1234/oauth"));
    assert_eq!(query(&right, "state").as_deref(), Some("x"));
}

#[test]
fn report_uses_live_check_shape() {
    let report = Report {
        base_url: "http://localhost:8080/".into(),
        user: "fresh mock users".into(),
        checked_at: "2026-11-12T00:00:00Z".into(),
        apps: vec![AppReport {
            app: "github".into(),
            outcome: Outcome::Fail,
            reason: "mcp: tools/list failed".into(),
            refreshed: None,
            read: None,
            api_read: None,
        }],
    };
    assert_eq!(
        report.text(),
        "FAIL github: mcp: tools/list failed\nSUMMARY pass=0 fail=1 skip=0\n"
    );
    assert_eq!(report.json()["apps"][0]["result"], "fail");
    assert_eq!(report.json()["fail"], 1);
    assert_eq!(report.exit_status(), 1);
}
