use super::*;
use authentication_service_rpc::api::{
    FusionAuthUserId, GithubLink, GoogleAccessToken, LinkedEmail, MacroUserIdStr,
    MicrosoftAccessToken, MicrosoftGrantBinding,
};
use authentication_service_rpc::{ErrorCode, ErrorResponse};

/// Answers every token request as unavailable: these tests never reach it.
struct UnreachableTokens;

fn unavailable() -> ErrorResponse {
    ErrorResponse::new(ErrorCode::Unavailable, "not reachable in tests")
}

impl ProviderTokens for UnreachableTokens {
    type Error = ErrorResponse;

    async fn google_access_token(
        &self,
        _fusionauth_user_id: FusionAuthUserId,
        _email: LinkedEmail,
    ) -> Result<GoogleAccessToken, ErrorResponse> {
        Err(unavailable())
    }

    async fn microsoft_access_token(
        &self,
        _binding: MicrosoftGrantBinding,
        _force_refresh: bool,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        Err(unavailable())
    }

    async fn microsoft_disconnect_token(
        &self,
        _binding: MicrosoftGrantBinding,
    ) -> Result<MicrosoftAccessToken, ErrorResponse> {
        Err(unavailable())
    }

    async fn github_link(
        &self,
        _user: MacroUserIdStr<'static>,
    ) -> Result<GithubLink, ErrorResponse> {
        Err(unavailable())
    }
}

#[tokio::test]
async fn lazy_connection_does_not_require_redis_at_construction_and_failures_remain_retryable() {
    let provider = GmailTokenProviderImpl::lazy(
        // Port zero is deliberately unavailable; no shared Redis or auth server
        // is needed to verify the host can construct its optional capability.
        redis::Client::open("redis://127.0.0.1:0").unwrap(),
        Arc::new(UnreachableTokens),
    );
    let TokenCacheConnection::Lazy { connection, .. } = &provider.redis_conn else {
        panic!("expected lazy token cache");
    };
    assert!(!connection.initialized());
    for _ in 0..2 {
        assert!(matches!(
            provider.connection().await,
            Err(EmailErr::ProviderErr(_))
        ));
        assert!(
            !connection.initialized(),
            "a failed attempt must not poison subsequent initialization"
        );
    }
}
