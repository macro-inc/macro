use axum::{
    Router,
    routing::{delete, get, patch, post, put},
};
use tower_cookies::CookieManagerLayer;

use crate::api::{ApiContext, context::EntityAccessServiceType};

// needs to be public in api crate for swagger
pub(in crate::api) mod agent_setup;
pub(in crate::api) mod delete_user;
pub(in crate::api) mod get_legacy_user_permissions;
pub(in crate::api) mod get_name;
pub(in crate::api) mod get_user_info;
pub(in crate::api) mod get_user_link_exists;
pub(in crate::api) mod get_user_organization;
pub(in crate::api) mod get_user_quota;
pub(in crate::api) mod patch_ai_consent;
pub(in crate::api) mod patch_tutorial;
pub(in crate::api) mod patch_user_group;
pub(in crate::api) mod patch_user_onboarding;
pub(in crate::api) mod post_get_names;
pub(in crate::api) mod post_get_names_with_email;
pub(in crate::api) mod post_profile_pictures;
pub(in crate::api) mod profile_picture_change;
pub(in crate::api) mod put_name;
pub(in crate::api) mod put_profile_picture;
pub(in crate::api) mod put_profile_picture_file;
pub(in crate::api) mod stripe;

pub fn router(state: ApiContext) -> Router<ApiContext> {
    Router::new().merge(router_with_auth(state))
}

fn router_with_auth(state: ApiContext) -> Router<ApiContext> {
    // Setup returns the agent account's lasting API key: people only.
    let people_only = axum::middleware::from_fn_with_state(
        state.authorization_state.clone(),
        super::middleware::refuse_program_agent_setup::handler,
    );
    Router::new()
        .route("/me", get(get_user_info::handler))
        .route("/me", delete(delete_user::handler))
        .route("/profile_pictures", post(post_profile_pictures::handler))
        .route("/profile_picture", put(put_profile_picture::handler))
        .route(
            "/profile_picture/file",
            post(put_profile_picture_file::create_upload_handler)
                .put(put_profile_picture_file::handler),
        )
        .route(
            "/agent_setup",
            post(agent_setup::handler).layer(people_only),
        )
        .route("/name", put(put_name::handler))
        .route("/name", get(get_name::handler))
        .route("/get_names", post(post_get_names::handler_external))
        .route(
            "/get_names_with_email",
            post(post_get_names_with_email::handler),
        )
        .route("/link_exists", get(get_user_link_exists::handler))
        .route("/tutorial", patch(patch_tutorial::handler))
        .route("/ai_consent", patch(patch_ai_consent::handler))
        .route("/quota", get(get_user_quota::handler))
        .route(
            "/stripe/trial_eligibility",
            get(stripe::trial_eligibility::trial_eligibility),
        )
        .route(
            "/stripe/checkoutv2",
            post(
                stripe::create_checkout_session_v2::create_checkout_session::<
                    EntityAccessServiceType,
                >,
            ),
        )
        .route(
            "/stripe/portal",
            post(stripe::create_portal_session::create_portal_session),
        )
        .route(
            "/stripe/plan",
            post(stripe::change_plan::change_plan)
                .get(stripe::subscription_status::subscription_status),
        )
        .route(
            "/legacy_user_permissions",
            get(get_legacy_user_permissions::handler),
        )
        .route("/organization", get(get_user_organization::handler))
        .route("/group", patch(patch_user_group::handler))
        .route("/onboarding", patch(patch_user_onboarding::handler))
        .route(
            "/desktop_link_email",
            post(crate::api::mobile_welcome_email::desktop_link_handler),
        )
        .layer(CookieManagerLayer::new())
}
