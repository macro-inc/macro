//! Request shared by HTTP and agent callers changing a company logo.

use crm_core::company_logo::CompanyLogoUpdate;
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

/// Choose an uploaded image, copy a public image, or restore the automatic logo.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum SetCompanyLogoRequest {
    /// A completed static image upload owned by the caller.
    File {
        /// The uploaded static image's id.
        #[serde(rename = "fileId")]
        file_id: Uuid,
    },
    /// Import a public PNG, JPEG, GIF or WebP image, at most 2 MiB.
    PublicUrl {
        /// Public HTTP(S) image URL. The server copies the bytes into static storage.
        url: String,
    },
    /// Remove the override and show the primary domain's resolved logo.
    Automatic,
}

impl From<SetCompanyLogoRequest> for CompanyLogoUpdate {
    fn from(request: SetCompanyLogoRequest) -> Self {
        match request {
            SetCompanyLogoRequest::File { file_id } => Self::File(file_id),
            SetCompanyLogoRequest::PublicUrl { url } => Self::PublicUrl(url),
            SetCompanyLogoRequest::Automatic => Self::Automatic,
        }
    }
}
