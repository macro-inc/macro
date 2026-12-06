use super::*;

#[test]
fn gated_keeps_only_the_matching_blocks() {
    let template = "a<!--open-->O<!--/open-->b<!--closed-->C<!--/closed-->c";
    assert_eq!(gated(template, true), "aObc");
    assert_eq!(gated(template, false), "abCc");
}

#[test]
fn homepage_offers_signup_only_where_it_is_open() {
    let open = home(true, "https://connect.example", 12);
    assert!(open.contains(r#"href="/signup""#));
    assert!(open.contains("curl -d email=you@example.com https://connect.example/v1/signup"));
    assert!(open.contains("12 tools are live"));
    let closed = home(false, "https://connect.example", 12);
    assert!(!closed.contains("/signup"));
    assert!(!closed.contains("<!--"));
}

#[test]
fn llms_txt_documents_the_signup_call_only_where_it_is_open() {
    let open = llms(true, "https://connect.example");
    assert!(open.contains("curl -d email=you@example.com https://connect.example/v1/signup"));
    assert!(!open.contains("{{BASE}}"));
    let closed = llms(false, "https://connect.example");
    assert!(!closed.contains("/v1/signup"));
    assert!(closed.contains("Signup is closed"));
    assert!(closed.contains("https://connect.example/v1/connect-sessions"));
}

#[test]
fn connected_page_escapes_what_the_query_carries() {
    let page = connected(Some("error"), Some("<b>"), Some("<script>"));
    assert!(!page.contains("<script>"));
    assert!(!page.contains("<b>"));
    assert!(connected(Some("connected"), Some("notion"), None).contains("notion is connected"));
}

#[test]
fn onward_page_navigates_to_the_escaped_url_without_script() {
    let page = onward("https://vendor.example/authorize?a=1&b=\"x\"");
    assert!(!page.contains("<script"));
    assert!(page.contains(r#"<meta http-equiv="refresh" content="0;url=https://vendor.example/authorize?a=1&amp;b=&quot;x&quot;">"#));
    assert!(page.contains(r#"href="https://vendor.example/authorize?a=1&amp;b=&quot;x&quot;""#));
    assert_eq!(
        crate::test_support::onward_url(&page).as_deref(),
        Some("https://vendor.example/authorize?a=1&b=\"x\"")
    );
}

#[test]
fn connect_flow_pages_link_connects_own_policies() {
    for page in [
        bare("Connect Slack", "<h1>Connect Slack</h1>"),
        onward("https://slack.com/oauth/v2/authorize"),
        connected(Some("connected"), Some("slack"), None),
    ] {
        assert!(page.contains(r#"<a href="/privacy">Privacy</a>"#));
        assert!(page.contains(r#"<a href="/terms">Terms</a>"#));
        assert!(!page.contains("macro.com/privacy"));
        assert!(!page.contains("macro.com/terms"));
    }
}

/// What `/privacy` says Connect asks Google for: each Google bullet's
/// `data-app` and the scopes in its `data-scopes`, the scopes its sentence
/// was written against.
fn disclosed_google_apps(policy: &str) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut disclosed = std::collections::BTreeMap::new();
    for item in policy.split(r#"<li data-app=""#).skip(1) {
        let (app, rest) = item.split_once('"').unwrap();
        let scopes = rest
            .split_once(r#"data-scopes=""#)
            .and_then(|(_, rest)| rest.split_once('"'))
            .unwrap_or_else(|| panic!("/privacy: the bullet for {app} has no data-scopes"))
            .0;
        let mut scopes: Vec<String> = scopes.split_whitespace().map(str::to_owned).collect();
        scopes.sort();
        assert!(
            disclosed.insert(app.to_owned(), scopes).is_none(),
            "/privacy: {app} has two bullets"
        );
    }
    disclosed
}

/// Every Google scope a live app asks for, MCP and API consent together.
fn requested_google_apps(
    apps: &[connect_registry::App],
) -> std::collections::BTreeMap<String, Vec<String>> {
    apps.iter()
        .filter(|app| app.status == connect_registry::Status::Live)
        .filter_map(|app| {
            let mut scopes: Vec<String> = app
                .scopes
                .iter()
                .chain(app.api.iter().flat_map(|api| &api.scopes))
                .filter(|scope| scope.starts_with("https://www.googleapis.com/auth/"))
                .cloned()
                .collect();
            scopes.sort();
            scopes.dedup();
            (!scopes.is_empty()).then(|| (app.id.as_str().to_owned(), scopes))
        })
        .collect()
}

/// The differences between the policy's Google list and the catalog, one
/// line each; empty when the policy discloses exactly what is requested.
fn google_disclosure_gaps(policy: &str, apps: &[connect_registry::App]) -> Vec<String> {
    let disclosed = disclosed_google_apps(policy);
    let requested = requested_google_apps(apps);
    let mut gaps = Vec::new();
    for (app, scopes) in &requested {
        match disclosed.get(app) {
            None => gaps.push(format!(
                "{app} is live and asks Google for {scopes:?}, and /privacy doesn't disclose it"
            )),
            Some(said) if said != scopes => gaps.push(format!(
                "{app} asks Google for {scopes:?}, and /privacy was written for {said:?}"
            )),
            Some(_) => {}
        }
    }
    for app in disclosed.keys().filter(|app| !requested.contains_key(*app)) {
        gaps.push(format!(
            "/privacy discloses {app}, which isn't a live Google app in the catalog"
        ));
    }
    gaps
}

/// The privacy policy's Google list is the catalog's: Google's verification
/// compares the two. A Google app going live, leaving, or changing its scopes
/// fails here until `pages/privacy.html` says, in a sentence a person reads,
/// what the new access reaches, and its `data-scopes` names the scopes that
/// sentence covers. Bump the policy's effective date with it.
#[test]
fn privacy_policy_discloses_every_google_app_in_the_catalog() {
    let gaps = google_disclosure_gaps(
        include_str!("../../pages/privacy.html"),
        connect_registry::all_apps().unwrap(),
    );
    assert!(gaps.is_empty(), "{}", gaps.join("\n"));
}

#[test]
fn a_google_app_the_policy_doesnt_cover_is_caught() {
    let policy = include_str!("../../pages/privacy.html");
    let apps = connect_registry::all_apps().unwrap();
    let mut added = apps.to_vec();
    let mut keep = added
        .iter()
        .find(|app| app.id.as_str() == "google_tasks")
        .unwrap()
        .clone();
    keep.id = connect_registry::AppId::parse("google_keep").unwrap();
    keep.scopes = vec!["https://www.googleapis.com/auth/keep".to_owned()];
    keep.api = None;
    added.push(keep);
    assert_eq!(
        google_disclosure_gaps(policy, &added),
        [
            r#"google_keep is live and asks Google for ["https://www.googleapis.com/auth/keep"], and /privacy doesn't disclose it"#
        ]
    );

    let mut rescoped = apps.to_vec();
    let analytics = rescoped
        .iter_mut()
        .find(|app| app.id.as_str() == "google_analytics")
        .unwrap();
    analytics.scopes = vec!["https://www.googleapis.com/auth/analytics.edit".to_owned()];
    assert_eq!(google_disclosure_gaps(policy, &rescoped).len(), 1);

    let removed: Vec<_> = apps
        .iter()
        .filter(|app| app.id.as_str() != "youtube")
        .cloned()
        .collect();
    assert_eq!(
        google_disclosure_gaps(policy, &removed),
        ["/privacy discloses youtube, which isn't a live Google app in the catalog"]
    );
}

#[test]
fn every_font_the_stylesheet_names_is_served() {
    let named: Vec<&str> = CSS
        .split("url(")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(url, _)| url))
        .collect();
    assert!(!named.is_empty(), "the stylesheet names no fonts");
    for url in named {
        assert!(
            FONTS
                .iter()
                .any(|(path, bytes)| *path == url && bytes.starts_with(b"wOF2")),
            "{url} isn't served as a woff2 font"
        );
    }
}

/// Pins a rendered page under `snapshots/<name>.snap`, named so that moving a
/// test or a module doesn't rename its snapshot.
pub(crate) fn assert_page(name: &str, page: &str) {
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots"));
    settings.set_prepend_module_to_snapshot(false);
    settings.bind(|| insta::assert_snapshot!(name, page));
}

#[test]
fn layout_pages_are_pinned() {
    let base = "https://connect.example";
    assert_page("home_open", &home(true, base, 12));
    assert_page("home_closed", &home(false, base, 12));
    assert_page("llms_open", &llms(true, base));
    assert_page("llms_closed", &llms(false, base));
    assert_page(
        "page",
        &page("A & B <page>", "<p>Body & <b>bold</b></p>", true),
    );
    assert_page(
        "page_with_copy",
        &page_with_copy("Copy", r#"<pre id="x">a</pre>"#, false),
    );
    assert_page("prose", &prose("Terms", "<p>Read these.</p>", false));
    assert_page("bare", &bare("Connect <Slack>", "<h1>Connect Slack</h1>"));
    assert_page(
        "onward",
        &onward("https://vendor.example/authorize?a=1&b=\"x\"<y>"),
    );
    assert_page(
        "connected",
        &connected(Some("connected"), Some("Notion & <co>"), None),
    );
    assert_page(
        "connected_failed",
        &connected(Some("error"), None, Some("access_denied<&>")),
    );
    assert_page("connected_nothing", &connected(None, None, None));
}

/// Snapshots compare without trailing newlines; the layouts must still end in
/// one (askama drops a template file's last newline).
#[test]
fn layouts_end_in_one_newline() {
    for page in [
        page("Title", "<p>Body</p>", true),
        bare("Title", "<p>Body</p>"),
        onward("https://vendor.example/authorize"),
    ] {
        assert!(page.ends_with("</html>\n"), "{page:?}");
        assert!(!page.ends_with("\n\n"), "{page:?}");
    }
    assert!(head("Title", "").ends_with("<body>\n"));
}
