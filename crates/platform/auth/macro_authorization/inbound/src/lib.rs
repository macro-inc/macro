#![deny(missing_docs)]
//! Part of `macro_authorization`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound transport adapters for authorizing credentials.

/// Axum extractors backed by the authorization service.
pub mod axum;

#[allow(deprecated)]
pub use axum::{
    ACCOUNT_MANAGER_GRANT_HEADER, ACCOUNT_MANAGER_NEVER_REFUSAL, ACCOUNT_MANAGER_REFUSAL,
    ACCOUNT_MANAGER_SCOPE_HEADER, ACCOUNT_MANAGER_SCOPE_REFUSED_ATTRIBUTE, AccountHolderOrInternal,
    ActingEntity, ActingUser, ActingUserAuthorization, AnyPrincipal, AuthorizationPolicy,
    BOT_FOR_FUSIONAUTH_USER_ID_HEADER, BOT_FOR_MACRO_USER_ID_HEADER,
    BOT_FOR_ORGANIZATION_ID_HEADER, BOT_SCOPE_HEADER, BOT_TOKEN_HEADER, BotOnly,
    CODE_EXECUTION_HEADER, HARNESS_FOR_MACRO_USER_ID_HEADER, HARNESS_TOKEN_HEADER, HarnessOnly,
    INTERNAL_API_KEY_HEADER, INTERNAL_FUSIONAUTH_USER_ID_HEADER,
    INTERNAL_MACRO_ORGANIZATION_ID_HEADER, INTERNAL_MACRO_USER_ID_HEADER, InternalAuthorization,
    InternalEntity, InternalOnly, LEGACY_DSS_INTERNAL_API_KEY_HEADER,
    LEGACY_DSS_INTERNAL_MACRO_USER_ID_HEADER, MacroAuthorizationExtractor,
    MacroAuthorizationRejection, MacroAuthorizationState, NotAccountManager,
    OptionalMacroAuthorizationExtractor, PROGRAM_SIGN_IN_REFUSAL, RequireInternalLayer,
    SDK_RECEIVER_HEADER, SdkReceiver, USER_API_KEY_HEADER, UserBotOrHarness,
    UserBotOrHarnessAuthorization, UserBotOrHarnessEntity, UserOnly, UserOrBot,
    UserOrBotAuthorization, UserOrBotEntity, UserOrInternal, UserOrInternalAuthorization,
    UserOrInternalCaller, UserOrInternalEntity, UserOrInternalService,
    UserOrInternalServiceAuthorization, is_agent_run, is_program_run, refuse_account_manager,
    refuse_account_manager_principal, request_is_permission_gated, request_is_program,
    require_internal, rewrite_program_json,
};
