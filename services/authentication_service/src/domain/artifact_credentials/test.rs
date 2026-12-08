use super::*;
use macro_auth::middleware::decode_jwt::{JwtToken, JwtValidationArgs, handler};
use macro_user_id::cowlike::CowLike;

const PRIVATE: &str = include_str!(
    "../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);
const VIEWER: &str = "macro|viewer@example.com";

/// Knows one person.
struct Subjects;

impl TokenSubjects for Subjects {
    async fn subject(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<TokenSubject>, rootcause::Report> {
        Ok((user.as_ref() == VIEWER).then(|| TokenSubject {
            fusion_user_id: "fusion-viewer".into(),
            macro_user_id: VIEWER.into(),
            organization_id: Some(7),
        }))
    }
}

fn issuer() -> ArtifactCredentialIssuer<Subjects> {
    ArtifactCredentialIssuer::new(Subjects, "fixture".into(), PRIVATE.into())
}

fn request(user: &str, scope: ArtifactScope, lifetime: Duration) -> ArtifactCredentialRequest {
    ArtifactCredentialRequest {
        user: MacroUserIdStr::parse_from_str(user).unwrap().into_owned(),
        artifact_id: Uuid::from_u128(0xa271),
        scope,
        lifetime,
    }
}

/// The credential is the viewer's Macro API token, signing the artifact and
/// the artifact scope and nothing that would make it an agent's or a
/// routine's, and lapses within the asked lifetime.
#[tokio::test]
async fn a_credential_signs_the_viewer_the_artifact_and_its_scope() {
    for (scope, name, requested_lifetime) in [
        (
            ArtifactScope::View,
            "artifact_view",
            Duration::from_secs(300),
        ),
        (
            ArtifactScope::Use,
            "artifact_use",
            Duration::from_millis(300_500),
        ),
    ] {
        let issued = issuer()
            .issue(request(VIEWER, scope, requested_lifetime))
            .await
            .unwrap();
        let JwtToken::MacroApiToken(claims) = handler(
            &JwtValidationArgs::testing_macro_token("fixture", PUBLIC),
            &issued.token,
        )
        .unwrap() else {
            panic!("an artifact credential is a Macro API token");
        };
        assert_eq!(claims.macro_user_id, VIEWER);
        assert_eq!(claims.fusion_user_id, "fusion-viewer");
        assert_eq!(claims.macro_organization_id, Some(7));
        assert_eq!(claims.artifact_id, Some(Uuid::from_u128(0xa271)));
        assert_eq!(claims.agent_scope.as_deref(), Some(name));
        assert_eq!(claims.agent_id, None);
        assert_eq!(claims.routine_id, None);
        assert_eq!(claims.agent_correlation_id, None);
        // Whole seconds, as `exp` is, so a client never holds it past `exp`.
        assert_eq!(issued.expires_at.timestamp_subsec_nanos(), 0);
        let expires_at = usize::try_from(issued.expires_at.timestamp()).unwrap();
        assert!(expires_at <= claims.exp && claims.exp <= expires_at + 5);
        let lifetime = issued.expires_at - Utc::now();
        assert!(lifetime <= chrono::Duration::seconds(300));
        assert!(lifetime > chrono::Duration::seconds(290));
    }
}

/// A credential lives one to fifteen minutes, and only for a user who exists.
#[tokio::test]
async fn a_credential_is_short_lived_and_for_a_known_user() {
    for lifetime in [
        Duration::from_secs(59),
        Duration::from_millis(900_500),
        Duration::from_secs(15 * 60 + 1),
        Duration::from_secs(24 * 60 * 60),
    ] {
        assert!(matches!(
            issuer()
                .issue(request(VIEWER, ArtifactScope::View, lifetime))
                .await,
            Err(ArtifactCredentialError::InvalidLifetime)
        ));
    }
    for lifetime in [Duration::from_secs(60), Duration::from_secs(900)] {
        assert!(
            issuer()
                .issue(request(VIEWER, ArtifactScope::Use, lifetime))
                .await
                .is_ok()
        );
    }
    assert!(matches!(
        issuer()
            .issue(request(
                "macro|stranger@example.com",
                ArtifactScope::View,
                Duration::from_secs(300)
            ))
            .await,
        Err(ArtifactCredentialError::UnknownUser)
    ));
}
