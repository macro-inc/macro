//! What the suites share: users, sample values, and field-by-field comparisons
//! for model types without `PartialEq` (so secrets compare by value).

use std::time::Duration;

use connector_core::model::{
    Credential, MacroUserId, OAuthClient, Secret, SessionOutcome, StoredConnection, StoredSession,
};
use macro_user_id::user_id::MacroUserIdStr;

/// Far in the future (2096): expiries that no `expiring` or `overdue` case
/// asks about, so cases sharing one adapter don't see each other's rows.
pub(crate) const LATER: u64 = 4_000_000_000;

/// Where the time-window cases (`expiring`, `overdue`) put their rows:
/// 2027-01-15, well before [`LATER`].
pub(crate) const WINDOW: u64 = 1_800_000_000;

/// How long a suite waits for something that must happen before calling the
/// port broken. Never reached by a working adapter; under a paused tokio
/// clock it fires as soon as nothing else can run.
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

/// The user with this email address.
pub(crate) fn user(email: &str) -> MacroUserId {
    MacroUserIdStr::try_from_email(email)
        .unwrap_or_else(|e| panic!("{email:?} doesn't make a user ID: {e:?}"))
}

/// Whether two credentials are the same shape with the same values.
pub(crate) fn same_credential(a: &Credential, b: &Credential) -> bool {
    match (a, b) {
        (
            Credential::Token {
                access: a1,
                refresh: r1,
                expires_at: e1,
            },
            Credential::Token {
                access: a2,
                refresh: r2,
                expires_at: e2,
            },
        ) => a1 == a2 && r1 == r2 && e1 == e2,
        (Credential::Key(k1), Credential::Key(k2)) => k1 == k2,
        (
            Credential::Basic {
                username: u1,
                password: p1,
            },
            Credential::Basic {
                username: u2,
                password: p2,
            },
        ) => u1 == u2 && p1 == p2,
        (
            Credential::SigningSecret {
                key_id: k1,
                secret: s1,
            },
            Credential::SigningSecret {
                key_id: k2,
                secret: s2,
            },
        ) => k1 == k2 && s1 == s2,
        (
            Credential::ClientCredentials {
                client_id: c1,
                client_secret: s1,
                token: t1,
            },
            Credential::ClientCredentials {
                client_id: c2,
                client_secret: s2,
                token: t2,
            },
        ) => c1 == c2 && s1 == s2 && t1 == t2,
        _ => false,
    }
}

/// Every secret value in `c`.
pub(crate) fn secrets_of(c: &Credential) -> Vec<&str> {
    match c {
        Credential::Token {
            access, refresh, ..
        } => std::iter::once(access)
            .chain(refresh)
            .map(|s| s.0.as_str())
            .collect(),
        Credential::Key(key) => vec![&key.0],
        Credential::Basic { password, .. } => vec![&password.0],
        Credential::SigningSecret { secret, .. } => vec![&secret.0],
        Credential::ClientCredentials {
            client_secret,
            token,
            ..
        } => std::iter::once(client_secret)
            .chain(token.as_ref().map(|(t, _)| t))
            .map(|s| s.0.as_str())
            .collect(),
    }
}

/// One credential of every shape, with and without each optional part, whose
/// secrets all contain `tag` (so values from different calls never collide).
pub(crate) fn credential_shapes(tag: &str) -> Vec<(&'static str, Credential)> {
    let secret = |what: &str| Secret(format!("{what}-{tag}-5ec2e7"));
    vec![
        (
            "token with refresh and expiry",
            Credential::Token {
                access: secret("access"),
                refresh: Some(secret("refresh")),
                expires_at: Some(WINDOW),
            },
        ),
        (
            "bare token",
            Credential::Token {
                access: secret("lone-access"),
                refresh: None,
                expires_at: None,
            },
        ),
        ("key", Credential::Key(secret("api-key"))),
        (
            "basic",
            Credential::Basic {
                username: "ops@example.com".into(),
                password: Secret(format!("pässwörd ✓ {tag} 0x00\0end")),
            },
        ),
        (
            "basic with empty username",
            Credential::Basic {
                username: String::new(),
                password: secret("password-only"),
            },
        ),
        (
            "signing secret",
            Credential::SigningSecret {
                key_id: "AKIDEXAMPLE".into(),
                secret: secret("signing"),
            },
        ),
        (
            "client credentials with token",
            Credential::ClientCredentials {
                client_id: "client-typed-by-user".into(),
                client_secret: secret("client-secret"),
                token: Some((secret("minted"), WINDOW + 3600)),
            },
        ),
        (
            "client credentials without token",
            Credential::ClientCredentials {
                client_id: "client-typed-by-user".into(),
                client_secret: secret("fresh-client-secret"),
                token: None,
            },
        ),
    ]
}

/// Whether two OAuth clients are the same registration.
pub(crate) fn same_client(a: &OAuthClient, b: &OAuthClient) -> bool {
    a.id == b.id && a.secret == b.secret && a.auth == b.auth
}

/// Whether two outcomes are the same.
pub(crate) fn same_outcome(a: &SessionOutcome, b: &SessionOutcome) -> bool {
    match (a, b) {
        (SessionOutcome::Pending, SessionOutcome::Pending)
        | (SessionOutcome::Expired, SessionOutcome::Expired) => true,
        (SessionOutcome::Connected(c1), SessionOutcome::Connected(c2)) => c1 == c2,
        (SessionOutcome::Failed { reason: r1 }, SessionOutcome::Failed { reason: r2 }) => r1 == r2,
        _ => false,
    }
}

/// Whether two stored sessions agree on every field.
pub(crate) fn same_session(a: &StoredSession, b: &StoredSession) -> bool {
    a.id == b.id
        && a.user == b.user
        && a.target == b.target
        && a.scopes == b.scopes
        && a.callback_url == b.callback_url
        && a.state == b.state
        && a.expires_at == b.expires_at
        && same_outcome(&a.outcome, &b.outcome)
}

/// Whether two stored connections agree on every field but the version.
pub(crate) fn same_row_but_version(a: &StoredConnection, b: &StoredConnection) -> bool {
    a.connection == b.connection
        && a.config == b.config
        && a.sealed == b.sealed
        && a.client == b.client
        && a.expires_at == b.expires_at
        && a.issued_at == b.issued_at
}

/// Whether two stored connections agree on every field.
pub(crate) fn same_row(a: &StoredConnection, b: &StoredConnection) -> bool {
    same_row_but_version(a, b) && a.version == b.version
}
