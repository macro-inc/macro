//! A permanent delete can't be undone, so it refuses an account manager's
//! key: its extractor is a `NotAccountManager` policy, whose refusal
//! `macro_authorization_inbound`'s own tests cover. This fails to compile if
//! the handler drops the policy.

use axum::extract::{Path, State};
use entity_access_inbound::axum_extractors::DocumentAccessExtractor;
use macro_authorization_inbound::{MacroAuthorizationExtractor, NotAccountManager, UserOrInternal};
use permissions_types::share_permission::access_level::OwnerAccessLevel;

use super::{Params, permanently_delete_document_handler};
use crate::api::context::{ApiContext, AuthorizationService, EntityAccessService};

#[test]
fn permanent_delete_refuses_an_account_manager() {
    let _: fn(
        DocumentAccessExtractor<OwnerAccessLevel, EntityAccessService, AuthorizationService>,
        State<ApiContext>,
        MacroAuthorizationExtractor<AuthorizationService, NotAccountManager<UserOrInternal>>,
        Path<Params>,
    ) -> _ = permanently_delete_document_handler;
}
