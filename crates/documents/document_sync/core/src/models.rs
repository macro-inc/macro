use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[expect(
    missing_docs,
    reason = "Preserve the existing generated OpenAPI descriptions during the crate split."
)]
pub struct BulkWakeupRequest {
    pub document_ids: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[expect(
    missing_docs,
    reason = "Preserve the existing generated OpenAPI descriptions during the crate split."
)]
pub struct BulkWakeupResponse {
    pub dispatched: usize,
}
