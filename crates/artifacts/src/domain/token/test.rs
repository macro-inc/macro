use chrono::TimeZone;

use super::*;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";
const OTHER_DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000002";

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap()
}

fn viewer(email: &str) -> Viewer {
    Viewer::Person(MacroUserIdStr::try_from(format!("macro|{email}")).unwrap())
}

#[test]
fn a_token_opens_the_one_version_it_names() {
    let tokens = ContentTokens::new("secret");
    let issued = tokens
        .issue(DOCUMENT, 3, &viewer("ava@example.com"), now())
        .unwrap();

    let grant = tokens.verify(&issued.token, DOCUMENT, now()).unwrap();
    assert_eq!(grant.version, 3);
    assert_eq!(issued.expires_at, now() + TOKEN_LIFETIME);
}

#[test]
fn a_token_lasts_minutes() {
    let tokens = ContentTokens::new("secret");
    let issued = tokens
        .issue(DOCUMENT, 1, &viewer("ava@example.com"), now())
        .unwrap();

    let almost = now() + TOKEN_LIFETIME - chrono::Duration::seconds(1);
    tokens.verify(&issued.token, DOCUMENT, almost).unwrap();
    assert!(matches!(
        tokens.verify(&issued.token, DOCUMENT, now() + TOKEN_LIFETIME),
        Err(ArtifactError::InvalidToken)
    ));
    assert!(TOKEN_LIFETIME <= chrono::Duration::minutes(10));
}

#[test]
fn a_token_is_refused_on_another_artifact_or_with_another_secret() {
    let tokens = ContentTokens::new("secret");
    let issued = tokens
        .issue(DOCUMENT, 1, &viewer("ava@example.com"), now())
        .unwrap();

    assert!(tokens.verify(&issued.token, OTHER_DOCUMENT, now()).is_err());
    assert!(
        ContentTokens::new("other")
            .verify(&issued.token, DOCUMENT, now())
            .is_err()
    );
}

#[test]
fn a_document_permission_token_signed_with_the_same_secret_is_refused() {
    #[derive(Serialize)]
    struct DocumentPermission<'a> {
        document_id: &'a str,
        access_level: &'a str,
        iss: &'a str,
        exp: i64,
    }
    let token = jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &DocumentPermission {
            document_id: DOCUMENT,
            access_level: "view",
            iss: "document_storage_service",
            exp: (now() + chrono::Duration::hours(1)).timestamp(),
        },
        &EncodingKey::from_secret(b"secret"),
    )
    .unwrap();

    assert!(
        ContentTokens::new("secret")
            .verify(&token, DOCUMENT, now())
            .is_err()
    );
}

#[test]
fn the_token_names_the_viewer_without_revealing_them() {
    let tokens = ContentTokens::new("secret");
    let ava = tokens
        .issue(DOCUMENT, 1, &viewer("ava@example.com"), now())
        .unwrap();
    let ben = tokens
        .issue(DOCUMENT, 1, &viewer("ben@example.com"), now())
        .unwrap();

    let ava_grant = tokens.verify(&ava.token, DOCUMENT, now()).unwrap();
    let ben_grant = tokens.verify(&ben.token, DOCUMENT, now()).unwrap();
    assert_ne!(ava_grant.viewer, ben_grant.viewer);

    let payload = ava.token.split('.').nth(1).unwrap();
    let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .unwrap();
    let claims = String::from_utf8(claims).unwrap();
    assert!(!claims.contains("ava"), "{claims}");
}

#[test]
fn a_visitor_token_names_nobody_and_opens_one_version() {
    let tokens = ContentTokens::new("secret");
    let visitor = tokens.issue(DOCUMENT, 4, &Viewer::Visitor, now()).unwrap();
    let ava = tokens
        .issue(DOCUMENT, 4, &viewer("ava@example.com"), now())
        .unwrap();

    let grant = tokens.verify(&visitor.token, DOCUMENT, now()).unwrap();
    assert_eq!(grant.version, 4);
    assert_eq!(grant.viewer, "visitor");
    assert_ne!(
        grant.viewer,
        tokens.verify(&ava.token, DOCUMENT, now()).unwrap().viewer
    );
    assert!(
        tokens
            .verify(&visitor.token, OTHER_DOCUMENT, now())
            .is_err()
    );
    assert!(
        tokens
            .verify(&visitor.token, DOCUMENT, now() + TOKEN_LIFETIME)
            .is_err()
    );
}

#[test]
fn only_a_visitor_token_proves_a_visitor() {
    let tokens = ContentTokens::new("secret");
    let visitor = tokens.issue(DOCUMENT, 2, &Viewer::Visitor, now()).unwrap();
    let ava = tokens
        .issue(DOCUMENT, 2, &viewer("ava@example.com"), now())
        .unwrap();

    tokens
        .verify_visitor(&visitor.token, DOCUMENT, now())
        .unwrap();
    assert!(matches!(
        tokens.verify_visitor(&ava.token, DOCUMENT, now()),
        Err(ArtifactError::InvalidToken)
    ));
    assert!(
        tokens
            .verify_visitor(&visitor.token, OTHER_DOCUMENT, now())
            .is_err()
    );
    assert!(
        tokens
            .verify_visitor(&visitor.token, DOCUMENT, now() + TOKEN_LIFETIME)
            .is_err()
    );
}
