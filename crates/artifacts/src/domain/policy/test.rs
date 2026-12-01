use super::*;
use crate::domain::assets::FRAME_SCRIPT;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";

fn origins() -> ContentOrigins {
    ContentOrigins::new(
        "https",
        "artifacts.example.com",
        vec![
            "https://macro.com".to_owned(),
            "tauri://localhost".to_owned(),
        ],
    )
}

fn policy_of(headers: &[Header]) -> &str {
    headers
        .iter()
        .find(|(name, _)| *name == "content-security-policy")
        .map(|(_, value)| value.as_str())
        .unwrap()
}

#[test]
fn a_page_reaches_only_its_own_origin_and_submits_nowhere() {
    let headers = page_headers(&origins());
    let policy = policy_of(&headers);
    for directive in [
        "default-src 'self'",
        "connect-src 'self'",
        "frame-src 'none'",
        "form-action 'none'",
        "base-uri 'none'",
        "frame-ancestors https://frame.artifacts.example.com https://macro.com tauri://localhost;",
        "sandbox allow-scripts allow-same-origin",
    ] {
        assert!(policy.contains(directive), "{directive} in {policy}");
    }
    assert!(!policy.contains("allow-popups"));
    assert!(!policy.contains("allow-top-navigation"));
    assert!(!policy.contains("allow-forms"));
    // No source beyond the page's own origin, other than the frame and the
    // app allowed to embed it.
    assert!(
        !policy
            .replace("https://frame.artifacts.example.com", "")
            .replace("https://macro.com", "")
            .contains("https:")
    );
}

#[test]
fn the_frame_holds_only_this_artifact_and_only_macro_embeds_it() {
    let headers = frame_headers(&origins(), DOCUMENT);
    let policy = policy_of(&headers);
    assert!(policy.contains(&format!(
        "frame-src https://{DOCUMENT}.artifacts.example.com;"
    )));
    assert!(policy.contains("frame-ancestors https://macro.com tauri://localhost"));
    assert!(policy.contains("form-action 'none'"));
}

#[test]
fn the_frame_script_sandboxes_the_page_as_its_policy_does() {
    assert!(FRAME_SCRIPT.contains(&format!("'sandbox', '{PAGE_SANDBOX}'")));
}

#[test]
fn the_runtime_runs_before_any_page_script() {
    let html = b"<!doctype html><html><HEAD lang=en><script>go()</script></head></html>";
    let injected = String::from_utf8(inject_runtime(html, RuntimeVersion::V1)).unwrap();
    assert_eq!(
        injected,
        "<!doctype html><html><HEAD lang=en><script src=\"/__macro/runtime/1.js\"></script><script>go()</script></head></html>"
    );
}

#[test]
fn a_page_without_a_head_keeps_its_doctype_first() {
    let injected = String::from_utf8(inject_runtime(
        b"<!DOCTYPE html><header>x</header>",
        RuntimeVersion::V1,
    ))
    .unwrap();
    assert_eq!(
        injected,
        "<!DOCTYPE html><script src=\"/__macro/runtime/1.js\"></script><header>x</header>"
    );

    let injected = String::from_utf8(inject_runtime(b"<p>x</p>", RuntimeVersion::V1)).unwrap();
    assert_eq!(
        injected,
        "<script src=\"/__macro/runtime/1.js\"></script><p>x</p>"
    );
}
