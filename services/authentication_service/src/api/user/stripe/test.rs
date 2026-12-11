//! A plan change, a checkout and the billing portal move money, so each
//! refuses an account manager's key: its extractor is a
//! `NotAccountManager` policy, whose refusal `macro_authorization_inbound`'s
//! own tests cover. These fail to compile if a handler drops the policy.

use axum::{Json, extract::State};
use entity_access_core::models::OwnerTeamRole;
use entity_access_inbound::axum_extractors::OptionalMacroUserTeamExtractorV2;
use macro_authorization_inbound::{MacroAuthorizationExtractor, NotAccountManager, UserOrInternal};

use super::{change_plan, create_checkout_session_v2, create_portal_session};
use crate::api::context::{ApiContext, AuthorizationService, EntityAccessServiceType};

/// The extractor every money-moving Stripe route takes.
type HolderOnly =
    MacroAuthorizationExtractor<AuthorizationService, NotAccountManager<UserOrInternal>>;

#[test]
fn change_plan_refuses_an_account_manager() {
    let _: fn(State<ApiContext>, HolderOnly, Json<change_plan::ChangePlanRequest>) -> _ =
        change_plan::change_plan;
}

#[test]
fn checkout_refuses_an_account_manager() {
    let _: fn(
        State<ApiContext>,
        HolderOnly,
        OptionalMacroUserTeamExtractorV2<
            OwnerTeamRole,
            EntityAccessServiceType,
            AuthorizationService,
        >,
        Json<create_checkout_session_v2::CreateCheckoutSessionV2Request>,
    ) -> _ = create_checkout_session_v2::create_checkout_session::<EntityAccessServiceType>;
}

#[test]
fn portal_refuses_an_account_manager() {
    let _: fn(
        State<ApiContext>,
        HolderOnly,
        Json<create_portal_session::CreatePortalSessionRequest>,
    ) -> _ = create_portal_session::create_portal_session;
}
