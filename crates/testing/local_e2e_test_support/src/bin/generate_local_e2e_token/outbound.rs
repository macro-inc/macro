#[cfg(test)]
mod test;

use std::{num::NonZeroUsize, path::PathBuf};

use local_e2e_test_support::{
    LocalE2eConfig, LocalE2eSeed, LocalJwtClaims, encode_local_jwt_claims_with,
};
use rootcause::{Report, report};

use crate::core::{
    EXPIRY_SECONDS_ENV_KEY, LocalTokenProvider, LocalTokenSession, ResolvedClaims, SeedIdentity,
    TokenEnvironment,
};

pub(crate) struct LocalE2eTokenAdapter {
    repo_root: Option<PathBuf>,
}

impl LocalE2eTokenAdapter {
    pub(crate) fn new() -> Self {
        Self { repo_root: None }
    }

    #[cfg(test)]
    pub(crate) fn from_repo_root(repo_root: PathBuf) -> Self {
        Self {
            repo_root: Some(repo_root),
        }
    }
}

pub(crate) struct LoadedLocalTokenSession {
    config: LocalE2eConfig,
    environment: TokenEnvironment,
}

impl LocalTokenProvider for LocalE2eTokenAdapter {
    type Session = LoadedLocalTokenSession;

    fn load(&self) -> Result<Self::Session, Report> {
        // Keep only the top-level context message so dotenv parse errors cannot
        // echo raw lines from the env file that may contain signing secrets.
        let config = match &self.repo_root {
            Some(repo_root) => LocalE2eConfig::from_repo_root(repo_root.clone()),
            None => LocalE2eConfig::load(),
        }
        .map_err(|error| report!("{error}"))?;

        let seed = LocalE2eSeed::from_config(&config)
            .map_err(|error| report!("failed to load local E2E seed fixtures: {error}"))?;

        let environment = TokenEnvironment {
            default_email: seed.manifest.user.email,
            users: seed
                .users
                .into_iter()
                .map(|user| SeedIdentity {
                    email: user.email,
                    user_id: user.user_id,
                    fusion_user_id: user.fusion_user_id,
                    macro_user_id: user.macro_user_id,
                })
                .collect(),
            config_expiry_seconds: config.get(EXPIRY_SECONDS_ENV_KEY).map(str::to_owned),
        };

        Ok(LoadedLocalTokenSession {
            config,
            environment,
        })
    }
}

impl LocalTokenSession for LoadedLocalTokenSession {
    fn environment(&self) -> &TokenEnvironment {
        &self.environment
    }

    fn encode_token(&self, claims: &ResolvedClaims) -> Result<String, Report> {
        encode_local_jwt_claims_with(
            &self.config,
            LocalJwtClaims {
                fusion_user_id: &claims.fusion_user_id,
                macro_user_id: &claims.macro_user_id,
                organization_id: claims.organization_id,
                issuer: claims.issuer.as_deref(),
                expiry_seconds: claims.expiry_seconds.map(NonZeroUsize::get),
            },
        )
        .map_err(|error| report!("failed to encode local E2E token: {error}"))
    }
}
