// TODO: remove dependency on model crate
use s3_key::CONVERTED_DOCUMENT_FILE_NAME;
use shared_types::document::{BackfillSearchDocumentInformation, FileType};

/// Search text extractor message
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Eq, Debug)]
pub struct SearchExtractorMessage {
    /// The owner principal of the document: `macro|<email>`, `bot|<uuid>`, or a team UUID.
    /// The field keeps its historical name on the wire.
    pub user_id: String,
    /// The document id
    pub document_id: String,
    /// The file type of the document
    pub file_type: FileType,
    /// The version of the document
    ///
    /// The version may be "convert" for documents that have been converted to a different format
    /// like docx to pdf
    /// NOTE: this will become deprecated once we remove document versioning
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_version_id: Option<String>,
    /// Optional override for the target OpenSearch index (e.g. "documents_v1" for migration backfills)
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub index_override: Option<String>,
}

impl<'a> From<&'a BackfillSearchDocumentInformation> for SearchExtractorMessage {
    fn from(value: &'a BackfillSearchDocumentInformation) -> Self {
        match value.file_type {
            // A Word document is indexed from its converted PDF, or from its
            // live copy when it has one: the message the conversion's upload
            // sends.
            FileType::Docx => SearchExtractorMessage {
                user_id: value.owner.clone(),
                document_id: value.document_id.clone(),
                file_type: FileType::Docx,
                document_version_id: Some(CONVERTED_DOCUMENT_FILE_NAME.to_string()),
                index_override: None,
            },
            _ => SearchExtractorMessage {
                user_id: value.owner.clone(),
                document_id: value.document_id.clone(),
                file_type: value.file_type,
                document_version_id: Some(value.document_version_id.to_string()),
                index_override: None,
            },
        }
    }
}
