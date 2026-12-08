use crm_core::auth::CrmTeamReceipt;
use crm_core::model::{CrmCompanyForSoup, CrmError};
use crm_core::search_repo::{CrmCompanyNameMatch, CrmCompanySearchCursor};
use crm_core::search_service::CrmSearchService;
use entity_access_core::models::MemberTeamRole;
use macro_authorization_core::models::{
    InternalAuthConfig, MacroAuthorizationError, ValidatedCredential,
};
use macro_authorization_core::ports::{JwtValidator, NoBotAuthorizer, NoUserApiKeyAuthorizer};
use macro_authorization_core::service::MacroAuthorizationServiceImpl;
use rootcause::Report;
use uuid::Uuid;

/// Rejects JWTs in fixtures that authenticate through an internal API key.
#[derive(Clone)]
pub struct RejectSearchJwt;

impl JwtValidator for RejectSearchJwt {
    fn validate_credential(
        &self,
        _jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// Search authorization for internal test requests.
pub type InternalSearchAuthorization = MacroAuthorizationServiceImpl<RejectSearchJwt>;

/// Configure a service for tests that send an internal key and an acting user.
pub fn internal_search_authorization(api_key: &str) -> InternalSearchAuthorization {
    MacroAuthorizationServiceImpl::new(
        RejectSearchJwt,
        InternalAuthConfig {
            api_key: api_key.to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )
}

/// A CRM service for tests whose requests exclude CRM.
#[derive(Clone)]
pub struct UnusedCrmSearch;

impl CrmSearchService for UnusedCrmSearch {
    async fn search_company_names(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _term: &str,
        _excluded_terms: &[String],
        _company_ids: &[Uuid],
        _hidden: Option<bool>,
        _limit: i64,
        _cursor: Option<CrmCompanySearchCursor>,
    ) -> Result<Vec<CrmCompanyNameMatch>, CrmError> {
        unreachable!("test request excludes CRM")
    }

    async fn enrich_companies(
        &self,
        _access: &CrmTeamReceipt<MemberTeamRole>,
        _company_ids: &[Uuid],
    ) -> Result<Vec<CrmCompanyForSoup>, CrmError> {
        unreachable!("test request excludes CRM")
    }
}
