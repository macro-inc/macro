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
        MemberTeamRole, TeamRole, ViewAccessLevel,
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

/// Record a failed import write's kind on the current span. An error's
/// message can quote the imported record's name, address or stage, so only
/// its kind is recorded; the caller still gets the whole error.
fn traced<T>(result: Result<T, TransferError>) -> Result<T, TransferError> {
    if let Err(error) = &result {
        let kind = error.import_error_kind();
        tracing::Span::current().record("error.kind", kind);
        tracing::error!(error.kind = kind, "the CRM import call failed");
    }
    result
}

/// The viewer's receipt for `team`, the membership just read.
fn team_receipt(
    viewer: &Viewer,
    team: entity_access::domain::models::UserTeamInfo,
) -> Result<CrmTeamReceipt<MemberTeamRole>, TransferError> {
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

/// A view receipt on a CRM record, with the team and role it was minted
/// against.
type ViewedRecord = (EntityAccessReceipt<ViewAccessLevel>, Uuid, TeamRole);

/// A view receipt on a CRM record from its permission check; `None` when the
/// viewer cannot see it.
fn view_receipt(
    viewer: &Viewer,
    id: Uuid,
    entity_type: EntityType,
    found: Result<(EntityPermission, Uuid, TeamRole), AccessError>,
) -> Result<Option<ViewedRecord>, TransferError> {
    let (permission, team_id, team_role) = match found {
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
    /// The record this call made.
    Created(Uuid),
    /// The record the request made before, as it is now (its merge
    /// survivor).
    Replayed(Uuid),
    /// The contact the request made before but did not finish, finished now.
    Resumed(Uuid),
    /// A company: the one already holding its domain.
    Matched(Uuid),
    /// The record the request made before was deleted since, or the viewer
    /// can no longer see it; it is not made again.
    Unavailable,
}

impl Imported {
    /// The record, unless it is unavailable.
    pub fn record(self) -> Option<Uuid> {
        match self {
            Imported::Created(id)
            | Imported::Replayed(id)
            | Imported::Resumed(id)
            | Imported::Matched(id) => Some(id),
            Imported::Unavailable => None,
        }
    }
}

impl From<ImportedRecord> for Imported {
    fn from(made: ImportedRecord) -> Self {
        match made {
            ImportedRecord::Live {
                id,
                replayed: false,
                ..
            } => Imported::Created(id),
            ImportedRecord::Live { id, .. } => Imported::Replayed(id),
            ImportedRecord::Unavailable => Imported::Unavailable,
        }
    }
}

/// A record an import recorded, as the import names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum ImportTarget {
    /// A company.
    Company(Uuid),
    /// A contact.
    Contact(Uuid),
    /// A pipeline.
    Pipeline(Uuid),
    /// An entry `row` of `pipeline`.
    DealEntry {
        /// Its pipeline.
        pipeline: Uuid,
        /// Its row.
        row: Uuid,
    },
}

/// What a recorded import target is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolved {
    /// The record, as it is now: a company or contact merged away is its
    /// survivor.
    Live(Uuid),
    /// Deleted, trashed, or no longer visible to the viewer.
    Unavailable,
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
    /// The viewer's team for an import request, from one read of their
    /// membership: a viewer in no team any more left the request's team,
    /// which is a team change, not a refusal.
    async fn import_team(
        &self,
        viewer: &Viewer,
    ) -> Result<CrmTeamReceipt<MemberTeamRole>, TransferError> {
        let team = self
            .access
            .get_user_team(&viewer.user_id)
            .await?
            .ok_or(CrmError::ImportTeamChanged)?;
        team_receipt(viewer, team)
    }

    /// The viewer's team for an import's natural-key lookup, which must
    /// still be `team`, the one the import is written for.
    async fn lookup_team(
        &self,
        viewer: &Viewer,
        team: Uuid,
    ) -> Result<CrmTeamReceipt<MemberTeamRole>, TransferError> {
        let receipt = self.import_team(viewer).await?;
        if receipt.team_id() != team {
            return Err(CrmError::ImportTeamChanged.into());
        }
        Ok(receipt)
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

    /// `team`'s company for `domain`, looked up only while `team` is still
    /// the viewer's (else a team change): a lookup after the viewer moved
    /// never finds another team's company.
    #[tracing::instrument(skip_all, fields(%team), err)]
    pub async fn company_by_domain(
        &self,
        viewer: &Viewer,
        team: Uuid,
        domain: &str,
    ) -> Result<Option<Uuid>, TransferError> {
        let team = self.lookup_team(viewer, team).await?;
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
    /// existing contact with that address. A record the viewer cannot see
    /// (hidden, or under a hidden company) is unavailable. Pipelines need no
    /// lookup: [`Self::create_deal_pipeline`] returns the one the request
    /// made.
    #[tracing::instrument(name = "crm.import.requested", skip_all, fields(request_id = %request.id, kind = kind.as_ref(), error.kind = tracing::field::Empty))]
    pub async fn requested(
        &self,
        viewer: &Viewer,
        kind: ImportRecordKind,
        request: ImportRequest,
        pipeline: Option<Uuid>,
    ) -> Result<Requested, TransferError> {
        traced(
            async {
                match kind {
                    ImportRecordKind::Company | ImportRecordKind::Contact => {
                        let team = self.import_team(viewer).await?;
                        let found = self.crm.imported_record(&team, request, kind).await?;
                        Ok(match found {
                            None => Requested::Fresh,
                            Some(ImportedRecord::Unavailable) => Requested::Unavailable,
                            Some(ImportedRecord::Live { id, completed, .. }) => {
                                if !self.visible(viewer, id, kind).await? {
                                    Requested::Unavailable
                                } else if completed {
                                    Requested::Made(id)
                                } else {
                                    Requested::Unfinished(id)
                                }
                            }
                        })
                    }
                    ImportRecordKind::DealEntry => {
                        let pipeline = pipeline.ok_or_else(|| {
                            TransferError::Invalid(
                                "A deal entry is looked up in its pipeline.".into(),
                            )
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
            .await,
        )
    }

    /// What `target`, recorded by an import into `team`, is now, read the
    /// way a receipt's replay reads it: a company or contact by its merge
    /// survivor and the viewer's visibility of it; a pipeline live,
    /// untrashed, visible and in `team`; a deal entry still in its pipeline.
    /// A viewer whose team is no longer `team` gets a team change.
    #[tracing::instrument(name = "crm.import.resolve", skip_all, fields(%team, kind = target.as_ref(), outcome = tracing::field::Empty, error.kind = tracing::field::Empty))]
    pub async fn resolve(
        &self,
        viewer: &Viewer,
        team: Uuid,
        target: ImportTarget,
    ) -> Result<Resolved, TransferError> {
        let resolved = traced(
            async {
                let (kind, id) = match target {
                    ImportTarget::Company(id) => (ImportRecordKind::Company, id),
                    ImportTarget::Contact(id) => (ImportRecordKind::Contact, id),
                    ImportTarget::Pipeline(pipeline) => {
                        return self
                            .pipeline_now(viewer, team, pipeline, None, pipeline)
                            .await;
                    }
                    ImportTarget::DealEntry { pipeline, row } => {
                        return self
                            .pipeline_now(viewer, team, pipeline, Some(row), row)
                            .await;
                    }
                };
                let receipt = self.lookup_team(viewer, team).await?;
                let Some(now) = self.crm.imported_record_now(&receipt, kind, id).await? else {
                    return Ok(Resolved::Unavailable);
                };
                Ok(if self.visible(viewer, now, kind).await? {
                    Resolved::Live(now)
                } else {
                    Resolved::Unavailable
                })
            }
            .await,
        );
        if let Ok(resolved) = &resolved {
            let outcome = match resolved {
                Resolved::Live(now) if target_id(target) == *now => "live",
                Resolved::Live(_) => "merged",
                Resolved::Unavailable => "unavailable",
            };
            tracing::Span::current().record("outcome", outcome);
        }
        resolved
    }

    /// [`Self::resolve`] for a pipeline, or one of its entries: `id` is the
    /// record it names.
    async fn pipeline_now(
        &self,
        viewer: &Viewer,
        team: Uuid,
        pipeline: Uuid,
        row: Option<Uuid>,
        id: Uuid,
    ) -> Result<Resolved, TransferError> {
        let live = self
            .workflows
            .imported_live(viewer, team, pipeline, row)
            .await?;
        Ok(if live {
            Resolved::Live(id)
        } else {
            Resolved::Unavailable
        })
    }

    /// Whether the viewer can see company or contact `id` now.
    async fn visible(
        &self,
        viewer: &Viewer,
        id: Uuid,
        kind: ImportRecordKind,
    ) -> Result<bool, TransferError> {
        let entity_type = match kind {
            ImportRecordKind::Company => EntityType::CrmCompany,
            ImportRecordKind::Contact => EntityType::CrmContact,
            ImportRecordKind::Pipeline | ImportRecordKind::DealEntry => {
                return Err(TransferError::Invalid(
                    "Only companies and contacts are checked here.".into(),
                ));
            }
        };
        Ok(self.permission(viewer, id, entity_type).await?.is_some())
    }

    /// A record the request made before, as the viewer may see it.
    async fn replayed(
        &self,
        viewer: &Viewer,
        id: Uuid,
        kind: ImportRecordKind,
    ) -> Result<Imported, TransferError> {
        Ok(if self.visible(viewer, id, kind).await? {
            Imported::Replayed(id)
        } else {
            Imported::Unavailable
        })
    }

    /// Create a company for an import `request`, or return the company the
    /// request made before (its merge survivor), or unavailable once that was
    /// deleted or the viewer can no longer see it. A company made meanwhile
    /// for the same domain is returned instead; one the viewer cannot see is
    /// refused.
    #[tracing::instrument(name = "crm.import.create_company", skip_all, fields(request_id = %request.id, error.kind = tracing::field::Empty))]
    pub async fn create_company(
        &self,
        viewer: &Viewer,
        name: &str,
        domain: Option<&str>,
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        traced(
            async {
                let team = self.import_team(viewer).await?;
                match self.crm.import_company(&team, request, name, domain).await {
                    Ok(ImportedRecord::Live {
                        id, replayed: true, ..
                    }) => self.replayed(viewer, id, ImportRecordKind::Company).await,
                    Ok(made) => Ok(made.into()),
                    Err(CrmError::CompanyAlreadyExistsForTeam) => {
                        let existing = match domain {
                            Some(domain) => self.crm.get_company_by_domain(&team, domain).await?,
                            None => None,
                        };
                        existing
                            .map(|company| Imported::Matched(company.company.id))
                            .ok_or_else(|| {
                                TransferError::Invalid(
                                    "A company the user cannot see already has this domain.".into(),
                                )
                            })
                    }
                    Err(error) => Err(error.into()),
                }
            }
            .await,
        )
    }

    /// `team`'s contact holding `email` as any of its addresses, looked up
    /// only while `team` is still the viewer's (else a team change).
    #[tracing::instrument(skip_all, fields(%team), err)]
    pub async fn contact_by_email(
        &self,
        viewer: &Viewer,
        team: Uuid,
        email: &str,
    ) -> Result<Option<Uuid>, TransferError> {
        let team = self.lookup_team(viewer, team).await?;
        Ok(self
            .crm
            .get_contact_by_email(&team, email)
            .await?
            .map(|contact| contact.id))
    }

    /// The viewer's permission on an import's explicit company, refused
    /// first by their membership read with it (left `request_team`, or lost
    /// CRM access in it); `None` when an authorized member cannot see it.
    async fn import_company_permission(
        &self,
        viewer: &Viewer,
        company: Uuid,
        request_team: Uuid,
    ) -> Result<Option<ViewedRecord>, TransferError> {
        let found = self
            .access
            .get_import_crm_entity_permission_with_team(
                &viewer.user_id,
                company,
                EntityType::CrmCompany,
            )
            .await?;
        let found = super::auth::import_access(found, request_team)?;
        view_receipt(viewer, company, EntityType::CrmCompany, found)
    }

    async fn permission(
        &self,
        viewer: &Viewer,
        id: Uuid,
        entity_type: EntityType,
    ) -> Result<Option<ViewedRecord>, TransferError> {
        let found = self
            .access
            .get_crm_entity_permission_with_team(
                Some(&viewer.user_id),
                &id.to_string(),
                entity_type,
            )
            .await;
        view_receipt(viewer, id, entity_type, found)
    }

    /// Create a contact named `name` with `emails`, primary first, under
    /// `company` or, without one, filed by its address as CRM files new
    /// contacts, for an import `request`. Further addresses another contact
    /// already holds are left off. The create finishes only once every
    /// further address of this call was tried. A contact the request made
    /// before is found by its receipt first, wherever it is filed now: one
    /// left unfinished gets this call's further addresses, without resolving
    /// `company` again.
    #[tracing::instrument(name = "crm.import.create_contact", skip_all, fields(request_id = %request.id, emails = emails.len(), error.kind = tracing::field::Empty))]
    pub async fn create_contact(
        &self,
        viewer: &Viewer,
        name: &str,
        emails: &[String],
        company: Option<Uuid>,
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        traced(
            async {
                let further = emails.get(1..).unwrap_or_default();
                let team = self.import_team(viewer).await?;
                if let Some(made) = self
                    .crm
                    .imported_record(&team, request, ImportRecordKind::Contact)
                    .await?
                {
                    return self
                        .made_contact(viewer, &team, request, made, further)
                        .await;
                }
                // A company the viewer cannot see is refused, never dropped:
                // filing the contact elsewhere would lose the association
                // silently. Unless another write made the request's contact
                // meanwhile, under the company as it was then.
                let company = match company {
                    Some(company) => match self
                        .import_company_permission(viewer, company, request.team_id)
                        .await?
                    {
                        Some(permission) => Some(permission),
                        // No second membership check: the refusal keeps this
                        // call's one classification.
                        None => {
                            return match self
                                .crm
                                .replayed_record(&team, request, ImportRecordKind::Contact)
                                .await?
                            {
                                Some(made) => {
                                    self.made_contact(viewer, &team, request, made, further)
                                        .await
                                }
                                None => Err(TransferError::Invalid(
                                    "Its company is not visible to the user.".into(),
                                )),
                            };
                        }
                    },
                    None => None,
                };
                let primary = emails.first().map(String::as_str);
                let completed = further.is_empty();
                let made = match company {
                    Some((receipt, team_id, team_role)) => {
                        let receipt = CrmCompanyReceipt::new(receipt, team_id, team_role);
                        self.crm
                            .import_contact(
                                ImportContactParent::Company {
                                    company: &receipt,
                                    team: &team,
                                },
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
                match made {
                    ImportedRecord::Live {
                        id,
                        replayed: false,
                        completed: true,
                    } => Ok(Imported::Created(id)),
                    ImportedRecord::Live {
                        id,
                        replayed: false,
                        completed: false,
                    } => Ok(
                        match self
                            .finish_contact(viewer, &team, request, id, further)
                            .await?
                        {
                            Imported::Unavailable => Imported::Unavailable,
                            _ => Imported::Created(id),
                        },
                    ),
                    replayed => {
                        self.made_contact(viewer, &team, request, replayed, further)
                            .await
                    }
                }
            }
            .await,
        )
    }

    /// A contact the request made before, as it is now: finished with
    /// `further` addresses when it was left unfinished.
    async fn made_contact(
        &self,
        viewer: &Viewer,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        made: ImportedRecord,
        further: &[String],
    ) -> Result<Imported, TransferError> {
        match made {
            ImportedRecord::Unavailable => Ok(Imported::Unavailable),
            ImportedRecord::Live {
                id,
                completed: false,
                ..
            } => Ok(
                match self
                    .finish_contact(viewer, team, request, id, further)
                    .await?
                {
                    Imported::Unavailable => Imported::Unavailable,
                    _ => Imported::Resumed(id),
                },
            ),
            ImportedRecord::Live { id, .. } => {
                self.replayed(viewer, id, ImportRecordKind::Contact).await
            }
        }
    }

    /// Add `further` addresses to the request's unfinished contact `contact`
    /// (its id now), then finish the request. A contact the viewer can no
    /// longer see or edit is unavailable.
    async fn finish_contact(
        &self,
        viewer: &Viewer,
        team: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        contact: Uuid,
        further: &[String],
    ) -> Result<Imported, TransferError> {
        let Some((receipt, team_id, team_role)) = self
            .permission(viewer, contact, EntityType::CrmContact)
            .await?
        else {
            return Ok(Imported::Unavailable);
        };
        let Ok(receipt) = receipt.try_into_requirement::<EditAccessLevel>() else {
            return Ok(Imported::Unavailable);
        };
        let receipt = CrmContactReceipt::new(receipt, team_id, team_role);
        for email in further {
            match self.crm.add_contact_email(&receipt, email).await {
                Ok(_) => {}
                // Held by another contact, already on this one (an earlier
                // call added it before stopping), or not an address.
                Err(
                    CrmError::ContactAlreadyExistsForTeam
                    | CrmError::ContactAlreadyExistsForCompany
                    | CrmError::InvalidRequest(_),
                ) => {}
                // The contact's team, the request's, was deleted since.
                Err(CrmError::CrmDisabledForTeam) => {
                    return Err(CrmError::ImportTeamChanged.into());
                }
                Err(error) => return Err(error.into()),
            }
        }
        self.crm.complete_import(team, request).await?;
        Ok(Imported::Resumed(contact))
    }

    /// Create a team-editable pipeline tracking companies, with `stages` in
    /// order and the fields imported deals fill, all in one transaction, for
    /// an import `request`; or return the pipeline the request made before,
    /// untouched (whatever was edited since, and whatever the source's stages
    /// are now), or unavailable once it was deleted or trashed.
    #[tracing::instrument(name = "crm.import.create_pipeline", skip_all, fields(request_id = %request.id, stages = stages.len(), error.kind = tracing::field::Empty))]
    pub async fn create_deal_pipeline(
        &self,
        viewer: &Viewer,
        name: &str,
        stages: &[String],
        request: ImportRequest,
    ) -> Result<Imported, TransferError> {
        traced(
            async {
                let imported = match self.workflows.imported_pipeline(viewer, request).await? {
                    Some(imported) => imported,
                    None => {
                        self.workflows
                            .import_pipeline(viewer, new_deal_pipeline(name, stages)?, request)
                            .await?
                    }
                };
                Ok(match imported {
                    ImportedPipelineOverview::Live {
                        overview,
                        replayed: false,
                    } => Imported::Created(overview.pipeline.pipeline.id),
                    ImportedPipelineOverview::Live { overview, .. } => {
                        Imported::Replayed(overview.pipeline.pipeline.id)
                    }
                    ImportedPipelineOverview::Unavailable => Imported::Unavailable,
                })
            }
            .await,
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
    #[tracing::instrument(name = "crm.import.add_deal_entry", skip_all, fields(%pipeline, request_id = %request.id, error.kind = tracing::field::Empty))]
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
        traced(
            self.workflows
                .import_entry(
                    viewer,
                    pipeline,
                    EntryAddition {
                        record: Some(RecordTarget::Id(deal.company)),
                        set,
                    },
                    request,
                )
                .await
                .map_err(TransferError::from)
                .map(|entry| match entry {
                    ImportedEntry::Live {
                        row,
                        replayed: false,
                    } => Imported::Created(row),
                    ImportedEntry::Live { row, .. } => Imported::Replayed(row),
                    ImportedEntry::Unavailable => Imported::Unavailable,
                }),
        )
    }
}

/// The record `target` names.
fn target_id(target: ImportTarget) -> Uuid {
    match target {
        ImportTarget::Company(id) | ImportTarget::Contact(id) | ImportTarget::Pipeline(id) => id,
        ImportTarget::DealEntry { row, .. } => row,
    }
}
