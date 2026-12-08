//! Request shared by HTTP and agent callers changing a company logo.

use crm_core::company_logo::CompanyLogoUpdate;
use serde::Deserialize;
use uuid::Uuid;

/// Choose an uploaded image, copy a public image, or restore the automatic logo.
#[derive(Debug, Clone, Deserialize)]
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
    Automatic {},
}

impl From<SetCompanyLogoRequest> for CompanyLogoUpdate {
    fn from(request: SetCompanyLogoRequest) -> Self {
        match request {
            SetCompanyLogoRequest::File { file_id } => Self::File(file_id),
            SetCompanyLogoRequest::PublicUrl { url } => Self::PublicUrl(url),
            SetCompanyLogoRequest::Automatic {} => Self::Automatic,
        }
    }
}

// Utoipa does not apply deny_unknown_fields to internally tagged enum variants.
// Keep each alternative closed, matching the request parser and MCP schema.
impl utoipa::PartialSchema for SetCompanyLogoRequest {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, OneOfBuilder, Type};
        let variant = |source: &str| {
            ObjectBuilder::new()
                .schema_type(Type::Object)
                .property(
                    "source",
                    ObjectBuilder::new()
                        .schema_type(Type::String)
                        .enum_values(Some([source])),
                )
                .required("source")
                .additional_properties(Some(AdditionalProperties::FreeForm(false)))
        };
        OneOfBuilder::new()
            .item(variant("file").property("fileId", ObjectBuilder::new().schema_type(Type::String).format(Some(utoipa::openapi::schema::SchemaFormat::KnownFormat(utoipa::openapi::schema::KnownFormat::Uuid)))).required("fileId"))
            .item(variant("public_url")
                .property("url", ObjectBuilder::new().schema_type(Type::String)
                    .description(Some("Public HTTP(S) PNG, JPEG, GIF or WebP image, at most 2 MiB. Copied into static storage.")))
                .required("url"))
            .item(variant("automatic"))
            .into()
    }
}

impl utoipa::ToSchema for SetCompanyLogoRequest {}
