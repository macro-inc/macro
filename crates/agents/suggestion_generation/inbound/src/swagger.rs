//! The generation routes' OpenAPI, merged into the scheduler's spec that
//! serves them.

use utoipa::OpenApi;

/// The generation routes' OpenAPI.
#[derive(OpenApi)]
#[openapi(
    paths(
        crate::router::start_generation,
        crate::router::seen,
        crate::router::overview,
        crate::router::regenerate,
    ),
    components(schemas(
        suggestion_generation_core::model::GenerationStarted,
        suggestion_generation_core::model::RegenerationRunning,
        suggestion_generation_core::model::RegenerationRefusal,
        suggestion_generation_core::model::RegenerationCooldown,
        suggestion_generation_core::generation::GenerationOverview,
        suggestion_generation_core::generation::GenerationState,
        suggestion_generation_core::generation::GenerationStatus,
        suggestions::domain::model::GenerationTrigger,
    )),
    tags((name = "suggestions", description = "Generations of each person's suggestions and routine suggestions")),
)]
pub struct GenerationApiDoc;
