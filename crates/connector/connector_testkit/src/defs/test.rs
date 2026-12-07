use connector_core::provider_def::{ApiDef, ConnectDef};

use super::*;

const PARENT: &str = r#"
id: parent
name: Parent
icon_url: https://parent.example.com/icon.png
scope_descriptions: { read: Read things }
connect:
  kind: oauth2_code
  authorize_url: https://auth.parent.example.com/authorize
  token_url: https://auth.parent.example.com/token
api:
  base_url: https://api.parent.example.com
  auth: { kind: bearer }
identify: { request: GET /me, account_id: /id, label: /name }
hooks: { classify: google_rate_limit }
"#;

const CHILD: &str = r#"
id: child
name: Child
alias: parent
api:
  base_url: https://child.parent.example.com/v2
  auth: { kind: bearer }
"#;

fn def(text: &str) -> ProviderDef {
    parse(text).unwrap_or_else(|e| panic!("{e}"))
}

fn base_url(api: Option<&ApiDef>) -> Option<&str> {
    api.map(|a| a.base_url.as_str())
}

#[test]
fn an_alias_inherits_every_section_it_leaves_out() {
    let parent = def(PARENT);
    let child = def(CHILD);
    assert!(child.connect.is_none() && child.identify.is_none());
    let resolved = resolve(&child, &[parent.clone(), child.clone()]).unwrap();
    assert_eq!(resolved.id.0, "child");
    assert_eq!(resolved.name, "Child");
    assert_eq!(resolved.alias, Some(ProviderId("parent".into())));
    assert!(matches!(
        &resolved.connect,
        Some(ConnectDef::Oauth2Code { authorize_url, .. })
            if authorize_url == "https://auth.parent.example.com/authorize"
    ));
    assert_eq!(
        resolved.identify.as_ref().map(|i| i.request.as_str()),
        Some("GET /me")
    );
    assert_eq!(
        base_url(resolved.api.as_ref()),
        Some("https://child.parent.example.com/v2"),
        "what the alias writes is its own"
    );
    assert_eq!(resolved.icon_url, parent.icon_url);
    assert_eq!(resolved.scope_descriptions, parent.scope_descriptions);
    assert_eq!(resolved.hooks, parent.hooks);
}

#[test]
fn a_chain_of_aliases_resolves_through_every_link() {
    let parent = def(PARENT);
    let child = def(CHILD);
    let grandchild = def("id: grandchild\nname: Grandchild\nalias: child\n");
    let all = [grandchild.clone(), child, parent];
    let resolved = resolve(&grandchild, &all).unwrap();
    assert_eq!(
        base_url(resolved.api.as_ref()),
        Some("https://child.parent.example.com/v2"),
        "the nearest parent's api"
    );
    assert!(resolved.connect.is_some() && resolved.identify.is_some());
    assert_eq!(
        app_owner(&grandchild, &all),
        Ok(ProviderId("parent".into()))
    );
}

#[test]
fn a_definition_without_an_alias_resolves_to_itself() {
    let parent = def(PARENT);
    let resolved = resolve(&parent, &[]).unwrap();
    assert_eq!(format!("{resolved:?}"), format!("{parent:?}"));
    assert_eq!(app_owner(&parent, &[]), Ok(parent.id.clone()));
}

#[test]
fn an_alias_with_its_own_connect_owns_its_app() {
    let parent = def(PARENT);
    let own = def(r#"
id: own
name: Own
alias: parent
connect: { kind: form, credential: key, fields: [{ name: key, label: Key, secret: true }] }
"#);
    assert_eq!(
        app_owner(&own, std::slice::from_ref(&parent)),
        Ok(ProviderId("own".into()))
    );
    assert_eq!(
        app_owner(&def(CHILD), &[parent]),
        Ok(ProviderId("parent".into()))
    );
}

#[test]
fn a_missing_parent_is_refused() {
    let err = resolve(&def(CHILD), &[]).unwrap_err();
    assert!(err.contains("child") && err.contains("parent"), "{err}");
    assert!(app_owner(&def(CHILD), &[]).is_err());
}

#[test]
fn an_alias_cycle_is_refused() {
    let a = def("id: a\nname: A\nalias: b\n");
    let b = def("id: b\nname: B\nalias: a\n");
    let err = resolve(&a, &[a.clone(), b.clone()]).unwrap_err();
    assert!(
        err.contains("cycle") && err.contains("a -> b -> a"),
        "{err}"
    );
    let own = def("id: own\nname: Own\nalias: own\n");
    assert!(
        resolve(&own, std::slice::from_ref(&own))
            .unwrap_err()
            .contains("cycle")
    );
}

#[test]
fn missing_sections_without_an_alias_are_refused() {
    let bare = def("id: bare\nname: Bare\n");
    let err = resolve(&bare, &[]).unwrap_err();
    for section in ["connect", "api", "identify"] {
        assert!(err.contains(section), "{err}");
    }
    let mut no_identify = def(PARENT);
    no_identify.identify = None;
    let err = resolve(&no_identify, &[]).unwrap_err();
    assert!(
        err.contains("identify") && !err.contains("connect"),
        "{err}"
    );
}
