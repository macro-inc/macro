//! The suggestions routes' OpenAPI, merged into the scheduler's spec that serves
//! them.

use utoipa::OpenApi;

/// The suggestions routes' OpenAPI.
#[derive(OpenApi)]
#[openapi(
    paths(
        crate::router::list_suggestions,
        crate::router::record_suggestions_viewed,
        crate::router::accept_suggestion,
        crate::router::dismiss_suggestion,
        crate::router::restore_suggestion,
        crate::router::stop_suggestion_run,
        crate::router::report_suggestion_run,
        crate::router::review_suggestions,
        crate::router::add_suggestion,
        crate::router::name_suggestion_topic,
        crate::router::rewrite_suggestion,
        crate::router::retire_suggestion,
        crate::router::attach_suggestion_draft,
    ),
    components(schemas(
        suggestions_core::model::Suggestion,
        suggestions_core::model::SuggestionKind,
        suggestions_core::model::KindName,
        suggestions_core::model::SuggestionState,
        suggestions_core::model::SuggestionStatus,
        suggestions_core::model::SuggestionRun,
        suggestions_core::run::RunStateName,
        suggestions_core::model::Category,
        suggestions_core::model::RunMode,
        suggestions_core::model::EntityAction,
        suggestions_core::model::Target,
        suggestions_core::model::SuggestionFeed,
        suggestions_core::model::FeedCounts,
        suggestions_core::model::SuggestionDraft,
        suggestions_core::topic::TopicName,
        suggestions_core::topic::Topic,
        suggestions_core::topic::TopicReason,
        suggestions_core::topic::NameTopic,
        suggestions_core::model::SuggestionsReview,
        suggestions_core::model::NewSuggestion,
        suggestions_core::model::RewriteSuggestion,
        crate::router::AcceptSuggestionRequest,
        crate::router::SuggestionChanged,
        suggestions_core::model::RetireSuggestionRequest,
        suggestions_core::model::AttachDraft,
        suggestions_core::model::RunReport,
        suggestions_core::model::SuggestionWriteOutcome,
    )),
    tags((name = "suggestions", description = "Each person's suggestions, and the tools generation sessions manage them with")),
)]
pub struct SuggestionsApiDoc;
