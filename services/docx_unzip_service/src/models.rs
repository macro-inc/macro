use std::borrow::Cow;

use anyhow::Context;
use model_owner::Owner;
use s3_key::{
    UPGRADED_DOCUMENT_FILE_NAME, build_docx_staging_bucket_document_key,
    build_docx_staging_bucket_upgraded_key,
};
use shared_types::document::SaveBomPart;

/// The parts of a DOCX staging bucket key:
/// `{owner}/{document_id}/{document_bom_id}.docx` for an upload, and
/// `{owner}/{document_id}/{document_bom_id}.upgraded[.{trace_id}].docx` for the
/// `.doc` upgrade of a legacy Word upload.
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug)]
pub struct DocumentKeyParts {
    pub owner: Owner,
    pub document_id: String,
    pub document_bom_id: i64,
    #[serde(default)]
    pub object: StagedObject,
}

/// Which object of a document's upload a staging key names.
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, Clone, Default)]
pub enum StagedObject {
    /// The file as uploaded.
    #[default]
    Upload,
    /// The `.doc` upgrade's output for a legacy Word upload, with the trace
    /// that asked for it.
    Upgraded { upstream_trace_id: Option<String> },
}

impl DocumentKeyParts {
    pub fn from_s3_key(key: &str) -> Result<Self, anyhow::Error> {
        // owner/document_id/document_bom_id.docx
        let split = key.split("/").collect::<Vec<&str>>();
        if split.len() != 3 {
            anyhow::bail!("invalid key format");
        }

        // S3 event notifications deliver keys form-encoded.
        let owner_segment = urlencoding::decode(split[0]).context("UTF-8")?;
        // The parse error quotes the segment, an email address for a user.
        let owner = Owner::from_principal_str(&owner_segment)
            .map_err(|_| anyhow::anyhow!("owner segment is not an owner principal"))?;
        let mut name = split[2].split(".");
        let document_bom_id = name
            .next()
            .unwrap_or_default()
            .parse::<i64>()
            .context("expect a number for verison id")?;
        let object = match (name.next(), name.next(), name.next()) {
            (Some(UPGRADED_DOCUMENT_FILE_NAME), Some(_), None) => StagedObject::Upgraded {
                upstream_trace_id: None,
            },
            (Some(UPGRADED_DOCUMENT_FILE_NAME), Some(trace_id), Some(_)) => {
                StagedObject::Upgraded {
                    upstream_trace_id: Some(trace_id.to_string()),
                }
            }
            _ => StagedObject::Upload,
        };
        Ok(Self {
            owner,
            document_id: split[1].to_string(),
            document_bom_id,
            object,
        })
    }

    pub fn to_key(&self) -> String {
        match &self.object {
            StagedObject::Upload => build_docx_staging_bucket_document_key(
                &self.owner,
                &self.document_id,
                self.document_bom_id,
            ),
            StagedObject::Upgraded { upstream_trace_id } => build_docx_staging_bucket_upgraded_key(
                &self.owner,
                &self.document_id,
                self.document_bom_id,
                upstream_trace_id.as_deref(),
            ),
        }
    }

    /// The key the `.doc` upgrade of this upload writes to, naming the trace
    /// that asks for it.
    pub fn upgraded(&self, upstream_trace_id: Option<String>) -> Self {
        Self {
            owner: self.owner.clone(),
            document_id: self.document_id.clone(),
            document_bom_id: self.document_bom_id,
            object: StagedObject::Upgraded { upstream_trace_id },
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, Clone)]
pub struct DocumentBomPart {
    pub sha: String,
    pub path: String,
    pub content: Vec<u8>,
}

impl From<DocumentBomPart> for SaveBomPart {
    fn from(val: DocumentBomPart) -> Self {
        SaveBomPart {
            sha: val.sha,
            path: val.path,
        }
    }
}

#[derive(sqlx::FromRow, serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BomPart {
    pub sha: String,
    pub path: String,
    pub id: String,
    pub document_bom_id: i64,
}

#[derive(serde::Serialize, serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DocxUploadJobSuccessDataInner {
    pub bom_parts: Vec<BomPart>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DocxUploadJobData {
    pub error: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<DocxUploadJobSuccessDataInner>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DocxUploadJobResult<'a> {
    pub job_id: Cow<'a, str>,
    pub status: Cow<'a, str>,
    pub job_type: Cow<'a, str>,
    pub data: DocxUploadJobData,
}

#[cfg(test)]
mod test;
