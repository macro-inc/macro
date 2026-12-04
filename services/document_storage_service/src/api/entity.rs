pub mod get_entity_permission;
pub mod get_outside_team_people;

use crate::api::context::ApiContext;
use axum::{Router, routing::get};

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route(
            "/{entity_type}/{entity_id}/permissions",
            get(get_entity_permission::handler),
        )
        .route(
            "/{entity_type}/{entity_id}/outside_team_people",
            get(get_outside_team_people::handler),
        )
}
