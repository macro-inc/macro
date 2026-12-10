//! What CSV imports and exports take and return, and the ports they use.

use databases_core::models::Viewer;
use entity_access_core::models::AccessError;
use uuid::Uuid;

use super::super::{
    crm_csv::CsvError, model::CrmError, pipeline_workflows::WorkflowError,
    pipelines::PipelineSharing,
};

/// Where an import reads its CSV from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvInput {
    /// The CSV text itself.
    Text(String),
    /// A CSV file in Macro the viewer can open.
    File(Uuid),
}

/// The pipeline a companies import puts Stage, Owner and Revenue into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineDestination {
    /// An existing company pipeline the viewer can edit.
    Existing(Uuid),
    /// A new company pipeline; unnamed, it is named after the file.
    New {
        /// Its name.
        name: Option<String>,
        /// Whether the team may edit it.
        sharing: PipelineSharing,
    },
}

/// A record an import could not add, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedRecord {
    /// The company's domain or the contact's email.
    pub key: String,
    /// What went wrong, in words the user can act on.
    pub reason: String,
}

/// What a companies import did.
#[derive(Debug, Clone, PartialEq)]
pub struct CompanyImportOutcome {
    /// Companies created.
    pub created: usize,
    /// Companies the team already had.
    pub existing: usize,
    /// Rows without a domain like acme.com.
    pub skipped_rows: usize,
    /// Companies that could not be created.
    pub failed: Vec<SkippedRecord>,
    /// The pipeline entries made from Stage, Owner and Revenue, when the
    /// CSV had any.
    pub pipeline: Option<PipelineImportOutcome>,
}

/// What a pipeline import did.
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineImportOutcome {
    /// The pipeline filled.
    pub pipeline_id: Uuid,
    /// Its name.
    pub pipeline_name: String,
    /// Entries added.
    pub added: usize,
    /// Rows whose record the pipeline already had before the import.
    pub already_present: usize,
    /// Companies or contacts the import created to add their entries.
    pub created_records: usize,
    /// Records that could not be found or created.
    pub unresolved: Vec<SkippedRecord>,
    /// Rows refused for a value their field cannot hold.
    pub invalid: Vec<SkippedRecord>,
    /// Rows without a domain or email.
    pub skipped_rows: usize,
    /// Pipeline fields the CSV filled.
    pub filled_fields: Vec<String>,
    /// Phone cells containing a refused number, left out without losing the row.
    pub invalid_cells: usize,
    /// CSV columns that match no field the import can fill.
    pub ignored_columns: Vec<String>,
    /// Options added to select fields so the CSV's values fit: field, labels.
    pub added_options: Vec<(String, Vec<String>)>,
}

/// A pipeline's entries as CSV text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineCsv {
    /// The pipeline's name, for a file holding the text.
    pub name: String,
    /// The CSV.
    pub text: String,
    /// Entries written.
    pub rows: usize,
    /// Whether every entry was written; a pipeline beyond the read limit
    /// is cut there.
    pub complete: bool,
}

/// A pipeline saved as a CSV file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineExport {
    /// The CSV file in Macro.
    pub document_id: Uuid,
    /// The file's name.
    pub file_name: String,
    /// Entries written.
    pub rows: usize,
    /// Whether every entry was written; a pipeline beyond the read limit
    /// is cut there.
    pub complete: bool,
}

/// A CSV file read from Macro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvFile {
    /// The file's name, without its extension.
    pub name: String,
    /// Its text.
    pub text: String,
}

/// What creating a company or contact did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    /// The new record's id.
    New(Uuid),
    /// The team already has it, where the viewer cannot see it.
    Exists,
    /// The CRM refused this creation attempt; the reason says why.
    Refused(String),
    /// A lock wait timed out without creating the record.
    Contended(String),
    /// The CRM refused the company's domain itself; no row for this domain can
    /// create a company in this import.
    DomainRefused(String),
}

/// What atomically creating a contact alongside a missing company did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContactWithCompanyCreated {
    /// The contact was created under the resolved or newly created company.
    New {
        /// The new contact's id.
        contact_id: Uuid,
        /// The company's id (for subsequent rows at the same domain).
        company_id: Uuid,
    },
    /// The contact already exists where the viewer cannot see it; no company was created.
    ContactExists,
    /// The contact itself was refused without creating a company.
    ContactRefused(String),
    /// A lock wait timed out without creating either record.
    Contended(String),
    /// The domain itself cannot hold a new company for this viewer.
    DomainRefused(String),
}

/// Why an import or export did not run.
#[derive(Debug, thiserror::Error)]
pub enum TransferError {
    /// The request or its CSV is unusable; the message says what to change.
    #[error("{0}")]
    Invalid(String),
    /// A CSV file could not be read or saved; the message says why.
    #[error("{0}")]
    File(String),
    /// A pipeline workflow refused or failed.
    #[error(transparent)]
    Workflow(#[from] WorkflowError),
    /// A CRM read or write failed.
    #[error(transparent)]
    Crm(#[from] CrmError),
    /// Access could not be established.
    #[error(transparent)]
    Access(#[from] AccessError),
}

impl TransferError {
    /// Whether an import request was refused because the caller's team is
    /// not the one it was planned for.
    pub fn team_changed(&self) -> bool {
        matches!(
            self,
            TransferError::Crm(CrmError::ImportTeamChanged)
                | TransferError::Workflow(WorkflowError::Crm(CrmError::ImportTeamChanged))
                | TransferError::Workflow(WorkflowError::Pipeline(
                    crate::pipelines::PipelineError::Crm(CrmError::ImportTeamChanged)
                ))
        )
    }

    /// What kind of failure this is, for telemetry: unlike its message, it
    /// never quotes a record's name, address or stage.
    pub fn import_error_kind(&self) -> &'static str {
        if self.team_changed() {
            return "team_changed";
        }
        match self {
            TransferError::Invalid(_) | TransferError::File(_) => "invalid",
            TransferError::Crm(error) => error.import_error_kind(),
            TransferError::Workflow(WorkflowError::Crm(error)) => error.import_error_kind(),
            TransferError::Workflow(_) => "pipeline",
            TransferError::Access(_) => "access",
        }
    }
}

impl From<CsvError> for TransferError {
    fn from(error: CsvError) -> Self {
        match error {
            CsvError::Invalid(message) => Self::Invalid(message),
        }
    }
}

/// Finds and creates the companies and contacts an import names, as the
/// viewer.
pub trait TransferRecords: Send + Sync + 'static {
    /// Whether phone columns become person fields; false keeps ordinary pipeline columns.
    fn phone_numbers_enabled(&self) -> impl Future<Output = Result<bool, CrmError>> + Send;

    /// Add normalized CSV phone values to visible people without replacing existing values.
    fn add_contact_phones(
        &self,
        viewer: &Viewer,
        phones: &[(Uuid, phone_number::PhoneNumber)],
    ) -> impl Future<Output = Result<u64, TransferError>> + Send;

    /// Resolve the requested domains to visible, non-archived company IDs in
    /// the viewer's team. Invalid domains are omitted so row creation can
    /// refuse them individually.
    fn company_domains_for(
        &self,
        viewer: &Viewer,
        domains: &[String],
    ) -> impl Future<Output = Result<std::collections::HashMap<String, Uuid>, TransferError>> + Send;

    /// Create a company named `name` for `domain`.
    fn create_company(
        &self,
        viewer: &Viewer,
        name: &str,
        domain: &str,
    ) -> impl Future<Output = Result<Created, TransferError>> + Send;

    /// The id of the team's contact with `email`.
    fn contact(
        &self,
        viewer: &Viewer,
        email: &str,
    ) -> impl Future<Output = Result<Option<Uuid>, TransferError>> + Send;

    /// Create a contact named `name` with `email` under `company`.
    fn create_contact(
        &self,
        viewer: &Viewer,
        company: Uuid,
        name: &str,
        email: &str,
    ) -> impl Future<Output = Result<Created, TransferError>> + Send;

    /// Atomically resolve or create the company for `email`'s domain and
    /// create the contact named `name` under it in one transaction, so a
    /// refused contact reservation never leaves an orphan company behind.
    fn create_contact_with_company(
        &self,
        viewer: &Viewer,
        name: &str,
        email: &str,
    ) -> impl Future<Output = Result<ContactWithCompanyCreated, TransferError>> + Send;
}

/// Reads and saves CSV files in Macro, as the viewer.
pub trait CsvFiles: Send + Sync + 'static {
    /// The CSV file `document` the viewer can open.
    fn read(
        &self,
        viewer: &Viewer,
        document: Uuid,
    ) -> impl Future<Output = Result<CsvFile, TransferError>> + Send;

    /// Save `text` as a CSV file named `name` in the viewer's files.
    fn save(
        &self,
        viewer: &Viewer,
        name: &str,
        text: String,
    ) -> impl Future<Output = Result<Uuid, TransferError>> + Send;
}
