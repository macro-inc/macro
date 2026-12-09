//! Typed one-shot process configuration loaded via `macro_env_var`.

use std::fmt;

use crate::core::target::SigningSecret;

macro_env_var::maybe_env_vars! {
    pub(crate) struct DatabaseUrl;
    pub(crate) struct RedisUri;
    pub(crate) struct UrlSigningHmac;
}

/// Optional process environment configuration loaded once during composition.
pub(crate) struct SandboxEnvConfig {
    database_url: Option<String>,
    redis_uri: Option<String>,
    signing_secret: SigningSecret,
}

impl SandboxEnvConfig {
    /// Load `DATABASE_URL`, `REDIS_URI`, and `URL_SIGNING_HMAC` once via `macro_env_var`.
    pub(crate) fn load() -> Self {
        let database_url = DatabaseUrl::new().and_then(|v| v.value().map(str::to_owned));
        let redis_uri = RedisUri::new().and_then(|v| v.value().map(str::to_owned));
        let raw_hmac = UrlSigningHmac::new();
        let signing_secret =
            SigningSecret::from_optional_env(raw_hmac.as_ref().and_then(UrlSigningHmac::value));

        Self {
            database_url,
            redis_uri,
            signing_secret,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_parts(
        database_url: Option<String>,
        redis_uri: Option<String>,
        signing_secret: SigningSecret,
    ) -> Self {
        Self {
            database_url,
            redis_uri,
            signing_secret,
        }
    }

    pub(crate) fn database_url(&self) -> Option<&str> {
        self.database_url.as_deref()
    }

    pub(crate) fn redis_uri(&self) -> Option<&str> {
        self.redis_uri.as_deref()
    }

    pub(crate) fn signing_secret(&self) -> SigningSecret {
        self.signing_secret.clone()
    }
}

impl fmt::Debug for SandboxEnvConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SandboxEnvConfig")
            .field("has_database_url", &self.database_url.is_some())
            .field("has_redis_uri", &self.redis_uri.is_some())
            .field("signing_secret", &self.signing_secret)
            .finish()
    }
}
