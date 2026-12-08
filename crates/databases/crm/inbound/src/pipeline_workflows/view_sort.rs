//! Named pipeline view sort contracts shared by HTTP and agent tools.

use crm_core::pipeline_workflows::{PipelineOverview, PipelineViewSort};
use databases_types::views::{DatabaseView, SortDirection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One field in a saved view's sort, first key first.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineSortField {
    /// An existing field name from the pipeline's fields, ignoring case.
    pub field: String,
    /// Ascending puts earliest/smallest first; descending puts newest/largest first.
    pub direction: SortDirection,
}

/// A named view the pipeline's editors can sort for everyone using it.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PipelineSavedView {
    /// Pass as viewId when changing this view's sort.
    pub id: Uuid,
    /// Its name.
    pub name: String,
    /// Its current sort keys, first key first; empty uses the table's order.
    pub sort: Vec<PipelineSortField>,
}

impl PipelineSavedView {
    pub(crate) fn new(view: &DatabaseView, overview: &PipelineOverview) -> Self {
        Self {
            id: view.id.into(),
            name: view.name.clone(),
            sort: view
                .query
                .sort
                .iter()
                .map(|key| PipelineSortField {
                    field: overview
                        .fields
                        .iter()
                        .find(|field| field.id == key.column)
                        .map_or_else(|| key.column.to_string(), |field| field.name.clone()),
                    direction: key.direction,
                })
                .collect(),
        }
    }
}

/// Replace a saved view's sort; filters and layout stay as they are.
#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineViewSortRequest {
    /// A saved view id from the pipeline's views. Null means All records,
    /// which is browser-local and is refused with instructions to choose a named view.
    pub view_id: Option<Uuid>,
    /// The complete sort, first key first. An empty list clears it.
    pub sort: Vec<PipelineSortField>,
}

impl From<&PipelineViewSortRequest> for PipelineViewSort {
    fn from(request: &PipelineViewSortRequest) -> Self {
        Self {
            view_id: request.view_id,
            sort: request
                .sort
                .iter()
                .map(|key| (key.field.clone(), key.direction))
                .collect(),
        }
    }
}
