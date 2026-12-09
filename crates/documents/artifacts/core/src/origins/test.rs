use super::*;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";

fn origins() -> ContentOrigins {
    ContentOrigins::new(
        "https",
        "artifacts.example.com",
        vec!["https://macro.com".to_owned()],
    )
}

#[test]
fn each_artifact_and_the_frame_have_their_own_origin() {
    let origins = origins();
    assert_eq!(
        origins.artifact_origin(DOCUMENT),
        format!("https://{DOCUMENT}.artifacts.example.com")
    );
    assert_eq!(
        origins.frame_origin(),
        "https://frame.artifacts.example.com"
    );
}

#[test]
fn hosts_name_the_frame_or_one_artifact() {
    let origins = origins();
    assert_eq!(
        origins.classify("frame.artifacts.example.com"),
        Some(ContentHost::Frame)
    );
    assert_eq!(
        origins.classify(&format!("{DOCUMENT}.Artifacts.Example.com.:443")),
        Some(ContentHost::Artifact(DOCUMENT.to_owned()))
    );
    for host in [
        "artifacts.example.com",
        "evil.artifacts.example.com",
        &format!("{DOCUMENT}.artifacts.example.com.evil.com"),
        &format!("a.{DOCUMENT}.artifacts.example.com"),
        "api.example.com",
    ] {
        assert_eq!(origins.classify(host), None, "{host}");
    }
}

#[test]
fn every_host_under_the_content_host_belongs_to_the_content_router() {
    let origins = origins();
    for host in [
        "artifacts.example.com",
        "evil.artifacts.example.com",
        "frame.artifacts.example.com:8443",
        "ARTIFACTS.EXAMPLE.COM.",
    ] {
        assert!(origins.owns(host), "{host}");
    }
    for host in [
        "api.example.com",
        "artifacts.example.com.evil.com",
        "notartifacts.example.com",
    ] {
        assert!(!origins.owns(host), "{host}");
    }
}

#[test]
fn the_frame_url_carries_the_page_only_in_its_fragment() {
    let origins = origins();
    let page = origins.page_url(DOCUMENT, "a.b-c_d", "scenes/empty.html");
    assert_eq!(
        page,
        format!("https://{DOCUMENT}.artifacts.example.com/t/a.b-c_d/scenes/empty.html")
    );

    let frame = origins.frame_url(DOCUMENT, 2, &page);
    let (before, fragment) = frame.split_once('#').unwrap();
    assert_eq!(
        before,
        format!("https://frame.artifacts.example.com/{DOCUMENT}?v=2")
    );
    assert!(!before.contains("a.b-c_d"));
    assert_eq!(fragment, page);
}

#[test]
fn a_local_content_host_keeps_its_port() {
    let origins = ContentOrigins::new("http", "artifacts.localhost:8086", Vec::new());
    assert_eq!(
        origins.artifact_origin(DOCUMENT),
        format!("http://{DOCUMENT}.artifacts.localhost:8086")
    );
    assert_eq!(
        origins.classify(&format!("{DOCUMENT}.artifacts.localhost:8086")),
        Some(ContentHost::Artifact(DOCUMENT.to_owned()))
    );
}
