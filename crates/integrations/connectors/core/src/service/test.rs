use super::*;

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn app_key(slug: &str) -> ConnectorKey {
    ConnectorKey::App(app(slug))
}

fn server_key(url: &str) -> ConnectorKey {
    ConnectorKey::Server(ServerUrl::parse(url).unwrap())
}

#[test]
fn a_sources_refusal_answers_as_the_error_it_means() {
    let refused =
        |refusal: SourceRefusal| refusal_error(rootcause::Report::new(refusal).into_dynamic());

    assert!(matches!(
        refused(SourceRefusal::NotFound(app_key("notion"))),
        ConnectorsError::NotFound(key) if key == app_key("notion")
    ));
    assert!(matches!(
        refused(SourceRefusal::NeedsReauth(app_key("notion"))),
        ConnectorsError::NeedsReauth(key) if key == app_key("notion")
    ));
    assert!(matches!(
        refused(SourceRefusal::Unsupported(app_key("notion"))),
        ConnectorsError::UnknownApp(slug) if slug == app("notion")
    ));
    assert!(matches!(
        refused(SourceRefusal::Unsupported(server_key(
            "https://tools.example.com/mcp"
        ))),
        ConnectorsError::NotFound(_)
    ));
    assert!(matches!(
        refused(SourceRefusal::NonPublic(
            ServerUrl::parse("http://10.0.0.1/mcp").unwrap()
        )),
        ConnectorsError::NonPublicServer(_)
    ));
    assert!(matches!(
        refused(SourceRefusal::EmptyName),
        ConnectorsError::EmptyName
    ));
    assert!(matches!(
        refused(SourceRefusal::MissingScope {
            key: app_key("slack"),
            needed: vec!["search:read".to_owned()],
        }),
        ConnectorsError::MissingScope { key, needed }
            if key == app_key("slack") && needed == ["search:read"]
    ));
    assert!(matches!(
        refused(SourceRefusal::Unavailable(app_key("slack"))),
        ConnectorsError::Unavailable(key) if key == app_key("slack")
    ));
    assert!(matches!(
        refusal_error(rootcause::report!("vendor down")),
        ConnectorsError::Internal(_)
    ));
}

/// Removals that span sources answer the one leaving the user the most to do.
#[test]
fn revocations_combine_to_the_one_left_to_do() {
    use crate::models::Revocation::{Failed, NotRevocable, Revoked};

    assert_eq!(Revoked.and(Revoked), Revoked);
    assert_eq!(Revoked.and(NotRevocable), NotRevocable);
    assert_eq!(NotRevocable.and(Revoked), NotRevocable);
    assert_eq!(NotRevocable.and(Failed), Failed);
    assert_eq!(Failed.and(Revoked), Failed);
}
