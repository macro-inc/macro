use scheduled_action_inbound::swagger::ApiDoc;
use suggestions_inbound::swagger::SuggestionsApiDoc;
use utoipa::OpenApi;

/// The scheduler's spec, with the suggestions routes it also serves.
fn main() {
    let mut openapi = ApiDoc::openapi();
    openapi.merge(SuggestionsApiDoc::openapi());
    openapi.merge(suggestion_generation_inbound::swagger::GenerationApiDoc::openapi());
    println!("{}", openapi.to_pretty_json().unwrap());
}
