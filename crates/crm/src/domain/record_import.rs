//! Records another CRM's import writes into the viewer's team CRM: companies
//! by domain, contacts by address, and Sales pipelines of deals. Every write
//! goes through [`CrmService`] and [`PipelineWorkflowService`] with the
//! viewer's own receipts, so an import keeps the access, validation and
//! field rules of the single-record tools.

use std::collections::HashMap;
use std::sync::Arc;

use databases::domain::models::Viewer;
use entity_access::domain::{
    models::{
        AccessError, EditAccessLevel, Entity, EntityAccessReceipt, EntityPermission, EntityType,
        MemberTeamRole, ViewAccessLevel,
    },
    ports::EntityAccessService,
};
use models_databases::MAX_OPTION_LABEL_LEN;
use uuid::Uuid;

use super::{
    auth::{CrmCompanyReceipt, CrmContactReceipt, CrmTeamReceipt},
    crm_csv::imported_domain,
    crm_transfer::TransferError,
    generic_email_domains::is_generic_email_domain,
    import_requests::{ImportRecordKind, ImportRequest, ImportedRecord},
    model::CrmError,
    pipeline_commercial::CURRENCIES,
    pipeline_workflows::{
        EntryAddition, FieldInput, FieldValue, ImportedEntry, ImportedPipelineOverview, NewField,
        NewFieldKind, NewPipeline, PipelineWorkflowService, RecordTarget,
    },
    pipelines::{PipelineRecordType, PipelineSharing},
    service::{CrmService, ImportContactParent},
};

/// What an import request made before, read ahead of any natural key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested {
    /// Nothing yet: look for an existing record, then create.
    Fresh,
    /// A contact whose further addresses were not all added: create again to
    /// finish it.
    Unfinished(Uuid),
    /// The record it made, as it is now (its merge survivor).
    Made(Uuid),
    /// The record it made was deleted since; it is not made again.
    Unavailable,
}

/// What an import create got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imported {
    /// The record: made now, made before, or (a company) the one already
    /// holding its domain.
    Record(Uuid),
    /// The record the request made before was deleted since; it is not made
    /// again.
    Unavailable,
}

impl From<ImportedRecord> for Imported {
    fn from(made: ImportedRecord) -> Self {
        match made {
            ImportedRecord::Live { id, .. } => Imported::Record(id),
            ImportedRecord::Unavailable => Imported::Unavailable,
        }
    }
}

#[cfg(test)]
mod test;

/// The deal's name on its entry.
pub const DEAL_FIELD: &str = "Deal";
/// The deal's close date.
pub const CLOSE_DATE_FIELD: &str = "Close date";
/// The deal's page in the source CRM; unique per deal, so it identifies the entry.
pub const SOURCE_LINK_FIELD: &str = "Source link";
/// A tracked pipeline's standard owner field.
const OWNER_FIELD: &str = "Owner";
/// A tracked pipeline's standard amount field.
const REVENUE_FIELD: &str = "Revenue";
/// Its paired currency.
const REVENUE_CURRENCY_FIELD: &str = "Revenue currency";
/// The protected outcome field.
const OUTCOME_FIELD: &str = "Outcome";
/// The stage field.
const STAGE_FIELD: &str = "Stage";

/// The domain CRM keys an imported company by: a bare domain, URL or address
/// reduced to its host, never a personal email provider.
pub fn company_domain(raw: &str) -> Option<String> {
    imported_domain(raw).filter(|domain| !is_generic_email_domain(domain))
}

/// Whether a pipeline amount may carry `code`.
pub fn supports_currency(code: &str) -> bool {
    CURRENCIES.contains(&code)
}

/// Where an imported deal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportedOutcome {
    /// Still open.
    Open,
    /// Closed won.
    Won,
    /// Closed lost.
    Lost,
}

impl ImportedOutcome {
    fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Won => "Won",
            Self::Lost => "Lost",
        }
    }
}

/// A deal to add as an entry tracking `company`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedDeal {
    /// The company.
    pub company: Uuid,
    /// Its name.
    pub name: String,
    /// One of the pipeline's stage labels.
    pub stage: Option<String>,
    /// Outcome.
    pub outcome: ImportedOutcome,
    /// Amount with its supported currency.
    pub amount: Option<(f64, String)>,
    /// `YYYY-MM-DD`.
    pub close_date: Option<String>,
    /// The owner, a team member's email.
    pub owner: Option<String>,
    /// Its page in the source CRM.
    pub link: String,
}

/// The entries of `pipeline` among `entries`, by each source link they carry.
pub fn entries_by_link<'a>(
    entries: impl IntoIterator<Item = (Uuid, Uuid, &'a [(String, FieldValue)])>,
    pipeline: Uuid,
) -> HashMap<String, Uuid> {
    entries
        .into_iter()
        .filter(|(holder, _, _)| *holder == pipeline)
        .flat_map(|(_, entry, fields)| {
            fields
                .iter()
                .filter(|(name, _)| name == SOURCE_LINK_FIELD)
                .flat_map(move |(_, value)| match value {
                    FieldValue::Links(links) => links.clone(),
                    _ => Vec::new(),
                })
                .map(move |link| (link, entry))
        })
        .collect()
}

/// The pipeline a source CRM's deal pipeline becomes. Its stages become the
/// options of its Stage field, made with the pipeline in one transaction; a
/// stage the database would refuse is refused here, before anything is
/// written, with a message that names it.
fn new_deal_pipeline(name: &str, stages: &[String]) -> Result<NewPipeline, TransferError> {
    let mut seen = std::collections::HashSet::new();
    for stage in stages {
        let label = stage.trim();
        if label.is_empty() || label.chars().count() > MAX_OPTION_LABEL_LEN {
            return Err(TransferError::Invalid(format!(
                "Stage labels must have 1 to {MAX_OPTION_LABEL_LEN} characters."
            )));
        }
        if !seen.insert(label.to_lowercase()) {
            return Err(TransferError::Invalid(format!(
                "The stage \"{label}\" appears twice; stage labels differ without case."
            )));
        }
    }
    let field = |name: &str, kind| NewField {
        name: name.into(),
        kind,
        options: Vec::new(),
    };
    Ok(NewPipeline {
        name: name.into(),
        record_type: Some(PipelineRecordType::Company),
        sharing: PipelineSharing::Team,
        stages: stages.to_vec(),
        fields: vec![
            field(DEAL_FIELD, NewFieldKind::Text),
            field(CLOSE_DATE_FIELD, NewFieldKind::Date),
            field(SOURCE_LINK_FIELD, NewFieldKind::Link),
        ],
    })
}

/// Imported records through the CRM services, as the viewer.
pub struct CrmRecordImports<Crm, Access, Workflows> {
    crm: Arc<Crm>,
    access: Arc<Access>,
    workflows: Arc<Workflows>,
}

impl<Crm, Access, Workflows> CrmRecordImports<Crm, Access, Workflows> {
    /// Imports through these services.
    pub fn new(crm: Arc<Crm>, access: Arc<Access>, workflows: Arc<Workflows>) -> Self {
        Self {
            crm,
            access,
            workflows,
        }
    }
}

impl<Crm, Access, Workflows> CrmRecordImports<Crm, Access, Workflows>
where
    Crm: CrmService,
    Access: EntityAccessService,
    Workflows: PipelineWorkflowService,
{
    async fn team(&self, viewer: &Viewer) -> Result<CrmTeamReceipt<MemberTeamRole>, TransferError> {
        let team = self
            .access
            .get_user_team(&viewer.user_id)
            .await?
            .ok_or_else(|| {
                TransferError::Invalid("The user is not in a team, so they have no CRM.".into())
            })?;
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            viewer.user_id.clone(),
            Entity {
                entity_id: team.team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role: team.role },
        )?;
        Ok(CrmTeamReceipt::from_team_receipt(receipt)?)
    }

    /// The viewer's team, when they may use its CRM.
    #[tracing::instrument(skip_all, err)]
    pub async fn crm_team(&self, viewer: &Viewer) -> Result<Option<Uuid>, TransferError> {
        Ok(self
            .crm
            .current_member_access(viewer.user_id.as_ref())
            .await?
            .and_then(|(team, access)| access.then_some(team)))
    }

    /// The team's company for `domain`.
    #[tracing::instrument(skip_all, err)]
    pub async fn company_by_domain(
        &self,
        viewer: &Viewer,
        domain: &str,
    ) -> Result<Option<Uuid>, TransferError> {
        let team = self.team(viewer).await?;
        Ok(self
            .crm
            .get_company_by_domain(&team, domain)
            .await?
            .map(|company| company.company.id))
    }

    /// What an import `request` made of a record of `kind`, when it made one
    /// (a deal entry's in `pipeline`): read before any natural key, so a
    /// record the request made is found again, and a contact whose further
    /// addresses were not all added is finished, never mistaken for an
    /// existing contact with that address. Pipelines need no lookup:
    /// [`Self::create_deal_pipeline`] returns the one the request made.
    #[tracing::instrument(skip_all, fields(request_id = %request.id, kind = kind.as_ref()), err)]
    pub async fn requested(
        &self,
        viewer: &Viewer,
        kind: ImportRecordKind,
        request: ImportRequest,
        pipeline: Option<Uuid>,
    ) -> Result<Requested, TransferError> {
        match kind {
            ImportRecordKind::Company | ImportRecordKind::Contact => {
                let team = self.team(viewer).await?;
                Ok(
                    match self.crm.imported_record(&team, request, kind).await? {
                        None => Requested::Fresh,
                        Some(ImportedRecord::Unavailable) => Requested::Unavailable,
                        Some(ImportedRecord::Live {
                            id,
                            completed: false,
                            ..
                        }) => Requested::Unfinished(id),
                        Some(ImportedRecord::Live { id, .. }) => Requested::Made(id),
                    },
                )
            }
            ImportRecordKind::DealEntry => {
                let pipeline = pipeline.ok_or_else(|| {
                    TransferError::Invalid("A deal entry is looked up in its pipeline.".into())
                })?;
                Ok(
                    match self
                        .workflows
                        .imported_entry(viewer, pipeline, request)
                        .await?
                    {
                        None => Requested::Fresh,
                        Some(ImportedEntry::Live { row, .. }) => Requested::Made(row),
                        Some(ImportedEntry::Unavailable) => Requested::Unavailable,
                    },
                )
            }
            ImportRecordKind::Pipeline => Ok(Requested::Fresh),
        }
    }

    /// Create a company for an import `request`, or return the company the
    /// request made before (its merge survivor), or unavailable once that was
    /// deleted. A company made meanwhile for the same domain is returned
    /// instead; one the viewer cannot see is refused.
    #[tracing::instrument(skip_all, fields(request_id = %request.id), err)]
    pub async fn create_company(
        &self,
        viewer: &Viewer,
        name: &str,
        domain: Option<&str>,
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        let team = self.team(viewer).await?;
        match self.crm.import_company(&team, request, name, domain).await {
            Ok(made) => Ok(made.into()),
            Err(CrmError::CompanyAlreadyExistsForTeam) => {
                let existing = match domain {
                    Some(domain) => self.crm.get_company_by_domain(&team, domain).await?,
                    None => None,
                };
                existing
                    .map(|company| Imported::Record(company.company.id))
                    .ok_or_else(|| {
                        TransferError::Invalid(
                            "A company the user cannot see already has this domain.".into(),
                        )
                    })
            }
            Err(error) => Err(error.into()),
        }
    }

    /// The team's contact holding `email` as any of its addresses.
    #[tracing::instrument(skip_all, err)]
    pub async fn contact_by_email(
        &self,
        viewer: &Viewer,
        email: &str,
    ) -> Result<Option<Uuid>, TransferError> {
        let team = self.team(viewer).await?;
        Ok(self
            .crm
            .get_contact_by_email(&team, email)
            .await?
            .map(|contact| contact.id))
    }

    async fn permission(
        &self,
        viewer: &Viewer,
        id: Uuid,
        entity_type: EntityType,
    ) -> Result<
        Option<(
            EntityAccessReceipt<ViewAccessLevel>,
            Uuid,
            entity_access::domain::models::TeamRole,
        )>,
        TransferError,
    > {
        let (permission, team_id, team_role) = match self
            .access
            .get_crm_entity_permission_with_team(
                Some(&viewer.user_id),
                &id.to_string(),
                entity_type,
            )
            .await
        {
            Ok(found) => found,
            Err(
                AccessError::NotFound(_)
                | AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_),
            ) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if !permission.satisfies::<ViewAccessLevel>() {
            return Ok(None);
        }
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            viewer.user_id.clone(),
            Entity {
                entity_id: id.to_string(),
                entity_type,
            },
            permission,
        )?;
        Ok(Some((receipt, team_id, team_role)))
    }

    /// Create a contact named `name` with `emails`, primary first, under
    /// `company` or, without one, filed by its address as CRM files new
    /// contacts, for an import `request`. Further addresses another contact
    /// already holds are left off. The create finishes only once every
    /// further address was tried, so a stopped one is finished by the next
    /// call; a contact the request made before is returned as it is now.
    #[tracing::instrument(skip_all, fields(request_id = %request.id, emails = emails.len()), err)]
    pub async fn create_contact(
        &self,
        viewer: &Viewer,
        name: &str,
        emails: &[String],
        company: Option<Uuid>,
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        let primary = emails.first().map(String::as_str);
        let completed = emails.len() <= 1;
        // A company the viewer cannot see is refused, never dropped: filing the
        // contact elsewhere would lose the association silently.
        let company = match company {
            Some(company) => Some(
                self.permission(viewer, company, EntityType::CrmCompany)
                    .await?
                    .ok_or_else(|| {
                        TransferError::Invalid("Its company is not visible to the user.".into())
                    })?,
            ),
            None => None,
        };
        let team = self.team(viewer).await?;
        let made = match company {
            Some((receipt, team_id, team_role)) => {
                let receipt = CrmCompanyReceipt::new(receipt, team_id, team_role);
                self.crm
                    .import_contact(
                        ImportContactParent::Company(&receipt),
                        request,
                        name,
                        primary,
                        completed,
                    )
                    .await?
            }
            None => {
                self.crm
                    .import_contact(
                        ImportContactParent::Team(&team),
                        request,
                        name,
                        primary,
                        completed,
                    )
                    .await?
            }
        };
        let (id, finished) = match made {
            ImportedRecord::Live { id, completed, .. } => (id, completed),
            ImportedRecord::Unavailable => return Ok(Imported::Unavailable),
        };
        if !finished {
            self.add_further_addresses(viewer, id, &emails[1..]).await?;
            self.crm.complete_import(&team, request).await?;
        }
        Ok(Imported::Record(id))
    }

    async fn add_further_addresses(
        &self,
        viewer: &Viewer,
        contact: Uuid,
        emails: &[String],
    ) -> Result<(), TransferError> {
        let (receipt, team_id, team_role) = self
            .permission(viewer, contact, EntityType::CrmContact)
            .await?
            .ok_or_else(|| {
                TransferError::Invalid("The new contact is not visible to the user.".into())
            })?;
        let receipt: EntityAccessReceipt<EditAccessLevel> = receipt
            .try_into_requirement()
            .map_err(|_| TransferError::Invalid("The user cannot edit the new contact.".into()))?;
        let receipt = CrmContactReceipt::new(receipt, team_id, team_role);
        for email in emails {
            match self.crm.add_contact_email(&receipt, email).await {
                Ok(_) => {}
                // Held by another contact, already on this one (an earlier
                // call added it before stopping), or not an address.
                Err(
                    CrmError::ContactAlreadyExistsForTeam
                    | CrmError::ContactAlreadyExistsForCompany
                    | CrmError::InvalidRequest(_),
                ) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Create a team-editable pipeline tracking companies, with `stages` in
    /// order and the fields imported deals fill, all in one transaction, for
    /// an import `request`; or return the pipeline the request made before,
    /// untouched (whatever was edited since), or unavailable once it was
    /// deleted or trashed.
    #[tracing::instrument(skip_all, fields(request_id = %request.id, stages = stages.len()), err)]
    pub async fn create_deal_pipeline(
        &self,
        viewer: &Viewer,
        name: &str,
        stages: &[String],
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        Ok(
            match self
                .workflows
                .import_pipeline(viewer, new_deal_pipeline(name, stages)?, request)
                .await?
            {
                ImportedPipelineOverview::Live { overview, .. } => {
                    Imported::Record(overview.pipeline.pipeline.id)
                }
                ImportedPipelineOverview::Unavailable => Imported::Unavailable,
            },
        )
    }

    /// The entries of `pipeline` tracking `company`, by source link. Read
    /// from the company's own entries, so its cost follows the company, never
    /// the pipeline's size.
    #[tracing::instrument(skip_all, fields(%pipeline, entries), err)]
    pub async fn deal_entries(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        company: Uuid,
    ) -> Result<HashMap<String, Uuid>, TransferError> {
        let entries = self.workflows.record_entries(viewer, &[company]).await?;
        let found = entries_by_link(
            entries.iter().flat_map(|group| {
                group.entries.iter().map(|entry| {
                    (
                        group.pipeline.pipeline.id,
                        entry.entry_id.into_uuid(),
                        entry.fields.as_slice(),
                    )
                })
            }),
            pipeline,
        );
        tracing::Span::current().record("entries", found.len());
        Ok(found)
    }

    /// Add one deal as an entry of `pipeline` for an import `request`, or
    /// return the entry the request added before, or unavailable once that
    /// row was deleted. Each deal has its own request, so a company can have
    /// several entries.
    #[tracing::instrument(skip_all, fields(%pipeline, request_id = %request.id), err)]
    pub async fn add_deal_entry(
        &self,
        viewer: &Viewer,
        pipeline: Uuid,
        deal: &ImportedDeal,
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        let one = |value: &str| FieldInput::One(value.to_owned());
        let mut set = vec![
            (DEAL_FIELD.to_owned(), one(&deal.name)),
            (OUTCOME_FIELD.to_owned(), one(deal.outcome.label())),
            (SOURCE_LINK_FIELD.to_owned(), one(&deal.link)),
        ];
        if let Some(stage) = &deal.stage {
            set.push((STAGE_FIELD.to_owned(), one(stage)));
        }
        if let Some((amount, currency)) = &deal.amount {
            set.push((REVENUE_FIELD.to_owned(), one(&amount.to_string())));
            set.push((REVENUE_CURRENCY_FIELD.to_owned(), one(currency)));
        }
        if let Some(date) = &deal.close_date {
            set.push((CLOSE_DATE_FIELD.to_owned(), one(date)));
        }
        if let Some(owner) = &deal.owner {
            set.push((OWNER_FIELD.to_owned(), one(owner)));
        }
        Ok(
            match self
                .workflows
                .import_entry(
                    viewer,
                    pipeline,
                    EntryAddition {
                        record: Some(RecordTarget::Id(deal.company)),
                        set,
                    },
                    request,
                )
                .await?
            {
                ImportedEntry::Live { row, .. } => Imported::Record(row),
                ImportedEntry::Unavailable => Imported::Unavailable,
            },
        )
    }
}
