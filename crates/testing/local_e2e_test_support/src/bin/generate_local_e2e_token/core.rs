#[cfg(test)]
mod test;

use std::num::NonZeroUsize;

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};

pub(crate) const DEFAULT_FUSION_USER_ID: &str = "00000000-0000-0000-0003-000000000001";
pub(crate) const EXPIRY_SECONDS_ENV_KEY: &str = "MACRO_API_TOKEN_EXPIRY_SECONDS";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TokenRequest {
    pub(crate) email: Option<String>,
    pub(crate) macro_user_id: Option<MacroUserIdStr<'static>>,
    pub(crate) fusion_user_id: Option<String>,
    pub(crate) expiry_seconds: Option<NonZeroUsize>,
    pub(crate) organization_id: Option<i32>,
    pub(crate) issuer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SeedIdentity {
    pub(crate) email: String,
    pub(crate) user_id: String,
    pub(crate) fusion_user_id: String,
    pub(crate) macro_user_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TokenEnvironment {
    pub(crate) default_email: String,
    pub(crate) users: Vec<SeedIdentity>,
    pub(crate) config_expiry_seconds: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedClaims {
    pub(crate) fusion_user_id: String,
    pub(crate) macro_user_id: String,
    pub(crate) organization_id: Option<i32>,
    pub(crate) issuer: Option<String>,
    pub(crate) expiry_seconds: Option<NonZeroUsize>,
}

pub(crate) trait LocalTokenSession {
    fn environment(&self) -> &TokenEnvironment;

    fn encode_token(&self, claims: &ResolvedClaims) -> Result<String, Report>;
}

pub(crate) trait LocalTokenProvider {
    type Session: LocalTokenSession;

    fn load(&self) -> Result<Self::Session, Report>;
}

pub(crate) fn generate_token(
    request: TokenRequest,
    provider: &impl LocalTokenProvider,
) -> Result<String, Report> {
    let session = provider.load()?;
    let claims = resolve_claims(request, session.environment())?;

    session.encode_token(&claims)
}

pub(crate) fn resolve_claims(
    request: TokenRequest,
    environment: &TokenEnvironment,
) -> Result<ResolvedClaims, Report> {
    let email = request
        .email
        .unwrap_or_else(|| environment.default_email.clone());
    let seed_user = environment
        .users
        .iter()
        .find(|user| user.email.eq_ignore_ascii_case(&email));

    let macro_user_id = request
        .macro_user_id
        .map(String::from)
        .or_else(|| {
            seed_user
                .map(|user| user.user_id.as_str())
                .filter(|id| !id.trim().is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| {
            MacroUserIdStr::try_from_email(&email)
                .map(String::from)
                .unwrap_or_else(|_| format!("macro|{email}"))
        });

    let fusion_user_id = request
        .fusion_user_id
        .or_else(|| {
            seed_user
                .map(|user| user.fusion_user_id.as_str())
                .filter(|id| !id.trim().is_empty())
                .map(str::to_owned)
        })
        .or_else(|| {
            seed_user
                .map(|user| user.macro_user_id.as_str())
                .filter(|id| !id.trim().is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| DEFAULT_FUSION_USER_ID.to_owned());

    let expiry_seconds = match request.expiry_seconds {
        Some(expiry_seconds) => Some(expiry_seconds),
        None => environment
            .config_expiry_seconds
            .as_deref()
            .map(parse_config_expiry_seconds)
            .transpose()?,
    };

    Ok(ResolvedClaims {
        fusion_user_id,
        macro_user_id,
        organization_id: request.organization_id,
        issuer: request.issuer,
        expiry_seconds,
    })
}

fn parse_config_expiry_seconds(raw: &str) -> Result<NonZeroUsize, Report> {
    raw.parse::<NonZeroUsize>()
        .map_err(|_| report!("{EXPIRY_SECONDS_ENV_KEY} must be a positive integer"))
}
