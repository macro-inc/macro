use super::*;
use crate::ast::{document::DocumentLiteral, project::ProjectLiteral};

#[test]
fn share_source_round_trips_in_document_and_project_literals() {
    let doc_direct = DocumentLiteral::ShareSource(ShareSource::Direct);
    let doc_json = serde_json::to_value(&doc_direct).unwrap();
    assert_eq!(doc_json, serde_json::json!({ "ss": "direct" }));
    assert!(matches!(
        serde_json::from_value::<DocumentLiteral>(doc_json).unwrap(),
        DocumentLiteral::ShareSource(ShareSource::Direct)
    ));

    let proj_team = ProjectLiteral::ShareSource(ShareSource::TeamOrChannel);
    let proj_json = serde_json::to_value(&proj_team).unwrap();
    assert_eq!(proj_json, serde_json::json!({ "ss": "team_or_channel" }));
    assert!(matches!(
        serde_json::from_value::<ProjectLiteral>(proj_json).unwrap(),
        ProjectLiteral::ShareSource(ShareSource::TeamOrChannel)
    ));
}

#[test]
fn share_source_round_trips_in_database_and_form_literals() {
    use crate::ast::{database::DatabaseLiteral, form::FormLiteral};

    let database = DatabaseLiteral::ShareSource(ShareSource::Direct);
    let database_json = serde_json::to_value(&database).unwrap();
    assert_eq!(database_json, serde_json::json!({ "ss": "direct" }));
    assert_eq!(
        serde_json::from_value::<DatabaseLiteral>(database_json).unwrap(),
        database
    );

    let form = FormLiteral::ShareSource(ShareSource::TeamOrChannel);
    let form_json = serde_json::to_value(&form).unwrap();
    assert_eq!(form_json, serde_json::json!({ "ss": "team_or_channel" }));
    assert_eq!(
        serde_json::from_value::<FormLiteral>(form_json).unwrap(),
        form
    );
}
