//! The companies and contacts a pipeline's rows reference, named for someone
//! who can view the pipeline.

use models_properties::service::property_value::PropertyValue;
use serde::Serialize;
use uuid::Uuid;

/// Most records one pipeline preview read names.
pub const MAX_RECORD_PREVIEWS: usize = 100;

/// The company or contact an entry tracks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRecord {
    /// The CRM company or contact id.
    pub id: Uuid,
    /// Its display name; `None` when the viewer cannot see the record.
    pub name: Option<String>,
    /// A company's primary domain, or a contact's email address.
    pub detail: Option<String>,
}

impl PipelineRecord {
    /// A record known only by its id.
    pub(crate) fn unnamed(id: Uuid) -> Self {
        Self {
            id,
            name: None,
            detail: None,
        }
    }

    /// Whether its name or detail contains `search`, ignoring case.
    pub(crate) fn matches(&self, search: &str) -> bool {
        let search = search.trim().to_lowercase();
        [&self.name, &self.detail]
            .into_iter()
            .flatten()
            .any(|text| text.to_lowercase().contains(&search))
    }
}

/// The company or contact a tracked pipeline's primary cell references.
pub(crate) fn record_id(cell: Option<&PropertyValue>) -> Option<Uuid> {
    match cell {
        Some(PropertyValue::EntityRef(references)) => references
            .first()
            .and_then(|reference| reference.entity_id.parse().ok()),
        _ => None,
    }
}
