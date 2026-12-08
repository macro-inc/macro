//! What the pipeline workflows take and return.

use std::collections::BTreeMap;

use databases_core::models::{RowId, TableDetail, TableVersion};
use databases_types::views::{DatabaseView, SortDirection};
use entity_access_core::models::AccessError;
use uuid::Uuid;

use super::super::{
    model::CrmError,
    pipelines::{
        AccessiblePipeline, PipelineError, PipelineRecordType, PipelineSharing,
        records::PipelineRecord,
    },
};
use super::{FieldInput, FieldValue, NewFieldKind, PipelineField};

/// Most rows a read scans; a larger pipeline is reported as incomplete.
pub const MAX_SCANNED_ROWS: usize = 5_000;

/// A pipeline with its fields in column order.
#[derive(Debug, Clone)]
pub struct PipelineOverview {
    /// The pipeline and the viewer's grant on it.
    pub pipeline: AccessiblePipeline,
    /// Its fields; a tracked pipeline's record field comes first.
    pub fields: Vec<PipelineField>,
    /// Saved views, shared by everyone who can open this pipeline.
    pub views: Vec<DatabaseView>,
    /// Its table's version when it was read.
    pub version: TableVersion,
}

impl PipelineOverview {
    pub(super) fn new(pipeline: AccessiblePipeline, table: TableDetail) -> Self {
        Self {
            fields: table
                .columns
                .iter()
                .map(|column| PipelineField::new(column, &pipeline.pipeline))
                .collect(),
            views: table.views,
            version: table.table.version,
            pipeline,
        }
    }

    /// The field named `name`, ignoring case.
    pub fn field(&self, name: &str) -> Result<&PipelineField, WorkflowError> {
        let name = name.trim();
        self.fields
            .iter()
            .find(|field| field.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                let names: Vec<&str> = self.fields.iter().map(|f| f.name.as_str()).collect();
                WorkflowError::Invalid(format!(
                    "Pipeline \"{}\" has no field \"{name}\". Its fields are: {}.",
                    self.pipeline.pipeline.name,
                    names.join(", ")
                ))
            })
    }

    /// The field naming the tracked record; a generic pipeline has none.
    pub(super) fn record_field(&self) -> Option<&PipelineField> {
        self.fields.iter().find(|field| field.is_record())
    }

    /// The field holding the currency code of a monetary field's amounts,
    /// found through the stable column pairing so renames keep it.
    pub fn currency_field(&self, amount: &PipelineField) -> Option<&PipelineField> {
        let pair = self
            .pipeline
            .pipeline
            .commercial_fields
            .money
            .iter()
            .find(|pair| pair.amount == amount.id)?;
        self.fields.iter().find(|field| field.id == pair.currency)
    }

    /// Whether every entry must hold a value: the field's own rule, or a
    /// protected Outcome or currency field.
    pub fn requires(&self, field: &PipelineField) -> bool {
        field.required
            || self
                .pipeline
                .pipeline
                .commercial_fields
                .is_system_select(field.id)
    }
}

/// One entry: the record it tracks, if any, and its filled-in fields.
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineEntryView {
    /// The entry, a row of the pipeline.
    pub entry_id: RowId,
    /// The company or contact it tracks; `None` in a generic pipeline.
    pub record: Option<PipelineRecord>,
    /// Its other fields that hold a value, in column order.
    pub fields: Vec<(String, FieldValue)>,
    /// Denominations by monetary field name, resolved through stable column roles.
    pub currencies: BTreeMap<String, String>,
}

/// Which entries to read, and how to order them.
#[derive(Debug, Clone, Default)]
pub struct EntryQuery {
    /// Field name and the value (or any of several values) it must hold.
    pub filters: Vec<(String, FieldInput)>,
    /// Only entries tracking one of these records.
    pub records: Vec<Uuid>,
    /// Text the record's name, domain or email must contain; in a generic
    /// pipeline, one of the entry's text fields.
    pub search: Option<String>,
    /// The field to order by, and whether to put the largest first.
    pub sort: Option<(String, bool)>,
    /// Most entries to return.
    pub limit: usize,
}

/// How many matched entries hold each option of a single-select field.
#[derive(Debug, Clone, PartialEq)]
pub struct OptionCounts {
    /// The field.
    pub field: String,
    /// Each option in the field's order, with its count.
    pub counts: Vec<(String, usize)>,
    /// Entries with no option.
    pub empty: usize,
}

/// A number total, grouped by denomination for monetary fields.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldTotal {
    /// The field being summarized.
    pub field: String,
    /// Currency code for money, absent for ordinary numeric fields.
    pub currency: Option<String>,
    /// Sum of matching values in this denomination.
    pub sum: f64,
}

/// The entries a query matched.
#[derive(Debug, Clone)]
pub struct FoundEntries {
    /// The pipeline read.
    pub pipeline: PipelineOverview,
    /// The first `limit` matches, in the requested order.
    pub entries: Vec<PipelineEntryView>,
    /// How many entries matched in all.
    pub matched: usize,
    /// Whether every entry was read; a pipeline beyond [`MAX_SCANNED_ROWS`]
    /// is not, so counts and totals cover only the rows read.
    pub complete: bool,
    /// Matched entries per option of each single-select field.
    pub counts: Vec<OptionCounts>,
    /// Sum of each number field over the matched entries.
    pub totals: Vec<FieldTotal>,
}

/// A record's entries in one pipeline.
#[derive(Debug, Clone)]
pub struct RecordEntries {
    /// The pipeline.
    pub pipeline: AccessiblePipeline,
    /// The entries tracking the records asked about.
    pub entries: Vec<PipelineEntryView>,
}

/// A company or contact to add, by id or by a contact's email address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordTarget {
    /// A CRM company or contact id.
    Id(Uuid),
    /// A contact's email: that contact, or in a company pipeline its company.
    Email(String),
}

/// One entry to add.
#[derive(Debug, Clone)]
pub struct EntryAddition {
    /// The record it tracks; a generic pipeline's entries name none.
    pub record: Option<RecordTarget>,
    /// Fields to fill in, by name.
    pub set: Vec<(String, FieldInput)>,
}

/// Entries to change: one by its id, or every entry tracking a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryTarget {
    /// One entry.
    Entry(RowId),
    /// The entries tracking this company or contact.
    Record(Uuid),
}

/// Fields to change on one entry.
#[derive(Debug, Clone)]
pub struct EntryUpdate {
    /// The entry; a record must have exactly one entry in the pipeline.
    pub target: EntryTarget,
    /// Fields to set, by name.
    pub set: Vec<(String, FieldInput)>,
}

/// Entries added, and requested records already in the pipeline.
#[derive(Debug, Clone)]
pub struct AddedEntries {
    /// The new entries.
    pub added: Vec<PipelineEntryView>,
    /// Existing entries of records that were not added again.
    pub already_present: Vec<PipelineEntryView>,
    /// The table's version after the write.
    pub version: Option<TableVersion>,
}

/// One field's value before and after an update.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldChange {
    /// The field.
    pub field: String,
    /// Its value before.
    pub before: Option<FieldValue>,
    /// Its value after.
    pub after: Option<FieldValue>,
    /// Denomination of the previous amount, when this is a monetary field.
    pub before_currency: Option<String>,
    /// Denomination of the saved amount, when this is a monetary field.
    pub after_currency: Option<String>,
}

/// An updated entry.
#[derive(Debug, Clone)]
pub struct UpdatedEntry {
    /// The entry.
    pub entry_id: RowId,
    /// The record it tracks; `None` in a generic pipeline.
    pub record: Option<PipelineRecord>,
    /// The fields set, as they were and are.
    pub changes: Vec<FieldChange>,
}

/// The entries an update wrote.
#[derive(Debug, Clone)]
pub struct UpdatedEntries {
    /// Each entry, in request order.
    pub updated: Vec<UpdatedEntry>,
    /// The table's version after the write.
    pub version: Option<TableVersion>,
}

/// The entries a removal deleted.
#[derive(Debug, Clone)]
pub struct RemovedEntries {
    /// Each entry as it was.
    pub removed: Vec<PipelineEntryView>,
    /// The table's version after the write.
    pub version: Option<TableVersion>,
}

/// A field to add to a pipeline.
#[derive(Debug, Clone)]
pub struct NewField {
    /// Its name, unique in the pipeline ignoring case.
    pub name: String,
    /// Its type.
    pub kind: NewFieldKind,
    /// A select field's options, in order.
    pub options: Vec<String>,
}

/// A pipeline to create.
#[derive(Debug, Clone)]
pub struct NewPipeline {
    /// Its name.
    pub name: String,
    /// Whether entries track companies or contacts; `None` for a generic
    /// pipeline, whose entries are free-form rows.
    pub record_type: Option<PipelineRecordType>,
    /// Whether the team may edit it.
    pub sharing: PipelineSharing,
    /// Its stages in order, replacing the team's default stages. A generic
    /// pipeline starts without a Stage field, so these add one.
    pub stages: Vec<String>,
    /// Fields to add after the standard ones, or a generic pipeline's Name.
    pub fields: Vec<NewField>,
}

/// What another CRM's import request made of a pipeline.
#[derive(Debug, Clone)]
pub enum ImportedPipelineOverview {
    /// The pipeline, as it is now.
    Live {
        /// The pipeline with its fields.
        overview: Box<PipelineOverview>,
        /// False when this call made it, true when an earlier call did.
        replayed: bool,
    },
    /// The pipeline the request made was deleted or trashed since.
    Unavailable,
}

/// What another CRM's import request made of a pipeline entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedEntry {
    /// The entry's row.
    Live {
        /// Its row id.
        row: Uuid,
        /// False when this call added it, true when an earlier call did.
        replayed: bool,
    },
    /// The entry the request added was deleted since.
    Unavailable,
}

/// Replace one saved view's sort, keeping its other settings.
#[derive(Debug, Clone)]
pub struct PipelineViewSort {
    /// The saved view; absent means the browser-local All records view.
    pub view_id: Option<Uuid>,
    /// Field names and directions, first key first; empty clears the sort.
    pub sort: Vec<(String, SortDirection)>,
}

/// Changes to a pipeline's name, sharing, fields and saved-view sort.
#[derive(Debug, Clone, Default)]
pub struct PipelineEdit {
    /// A new name.
    pub name: Option<String>,
    /// New team sharing; only the owner may change it.
    pub sharing: Option<PipelineSharing>,
    /// Fields to add.
    pub add_fields: Vec<NewField>,
    /// Fields to rename: current name, new name.
    pub rename_fields: Vec<(String, String)>,
    /// Fields to delete with their values.
    pub remove_fields: Vec<String>,
    /// Options to add to select fields: field, labels.
    pub add_options: Vec<(String, Vec<String>)>,
    /// Options to relabel: field, current label, new label.
    pub rename_options: Vec<(String, String, String)>,
    /// Options to delete, emptying the entries holding them: field, label.
    pub remove_options: Vec<(String, String)>,
    /// A saved view whose sort should change.
    pub view_sort: Option<PipelineViewSort>,
}

/// Why a workflow did not run.
#[derive(Debug, thiserror::Error)]
pub enum WorkflowError {
    /// The request names something the pipeline does not have, or asks for
    /// what it cannot do; the message says what to change.
    #[error("{0}")]
    Invalid(String),
    /// The caller may not make this change, such as a share from a session
    /// whose scope shares nothing.
    #[error("{0}")]
    Forbidden(String),
    /// The user belongs to no team, so has no CRM.
    #[error("the user is not in a team, so they have no CRM")]
    NoTeam,
    /// The pipeline refused or failed.
    #[error(transparent)]
    Pipeline(#[from] PipelineError),
    /// Reading CRM records failed.
    #[error(transparent)]
    Crm(#[from] CrmError),
    /// Access could not be established.
    #[error(transparent)]
    Access(#[from] AccessError),
}

impl WorkflowError {
    /// Whether a membership check refused an import: the caller's team
    /// changed, or they lost CRM access in it.
    pub fn membership_refusal(&self) -> bool {
        matches!(
            self,
            WorkflowError::Crm(CrmError::ImportTeamChanged | CrmError::AccessDenied)
                | WorkflowError::Pipeline(PipelineError::Crm(
                    CrmError::ImportTeamChanged | CrmError::AccessDenied
                ))
        )
    }

    /// Whether an import request was refused because the caller's team is
    /// not the one it was planned for.
    pub fn team_changed(&self) -> bool {
        matches!(
            self,
            WorkflowError::Crm(CrmError::ImportTeamChanged)
                | WorkflowError::Pipeline(PipelineError::Crm(CrmError::ImportTeamChanged))
        )
    }

    /// What kind of failure this is, for telemetry: unlike its message, it
    /// never quotes a pipeline's name, field or stage.
    pub fn import_error_kind(&self) -> &'static str {
        match self {
            WorkflowError::Invalid(_) => "invalid",
            WorkflowError::Forbidden(_) => "forbidden",
            WorkflowError::NoTeam => "no_team",
            WorkflowError::Pipeline(error) => error.import_error_kind(),
            WorkflowError::Crm(error) => error.import_error_kind(),
            WorkflowError::Access(_) => "access",
        }
    }
}
