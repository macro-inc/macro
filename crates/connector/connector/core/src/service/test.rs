use super::error_kind;
use crate::model::{ConnectionId, Error};

#[test]
fn error_kinds_name_the_variant_never_the_message() {
    let cases = [
        (Error::NotFound, "not_found"),
        (Error::NeedsReauth(ConnectionId("c".into())), "needs_reauth"),
        (Error::MissingScope { needed: vec![] }, "missing_scope"),
        (
            Error::RateLimited {
                retry_after_secs: 1,
            },
            "rate_limited",
        ),
        (Error::Invalid("typed-secret".into()), "invalid"),
        (Error::Unavailable, "unavailable"),
    ];
    for (e, kind) in cases {
        assert_eq!(error_kind(&e), kind, "{e:?}");
    }
}
