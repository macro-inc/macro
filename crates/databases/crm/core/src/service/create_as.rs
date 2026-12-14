//! Creating companies and contacts with a caller-chosen id, for interactive
//! creates that replay a request and for another CRM's import requests,
//! whose receipt is stamped in the record's own transaction.

use super::*;
use crate::import_requests::{ImportMark, ImportRecordKind, ImportRequest, ImportedRecord};

/// Where an imported contact goes.
#[derive(Clone, Copy)]
pub enum ImportContactParent<'a> {
    /// Under this company, which must be in `team`, the caller's current
    /// team (loaded afresh, not taken from the company's receipt).
    Company {
        /// The company.
        company: &'a CrmCompanyReceipt<ViewAccessLevel>,
        /// The caller's current team.
        team: &'a CrmTeamReceipt<MemberTeamRole>,
    },
    /// In the team, filed by its address as a new contact is.
    Team(&'a CrmTeamReceipt<MemberTeamRole>),
}

impl ImportContactParent<'_> {
    fn team(&self) -> &CrmTeamReceipt<MemberTeamRole> {
        match self {
            ImportContactParent::Company { team, .. } | ImportContactParent::Team(team) => team,
        }
    }
}

/// A company someone adds by hand.
#[derive(Clone, Copy)]
pub struct NewCompany<'a> {
    /// Its name.
    pub name: &'a str,
    /// Its domain, if it has one.
    pub domain: Option<&'a str>,
    /// Who sees it.
    pub visibility: RecordVisibility,
}

/// A person someone adds by hand. Blank optional fields are left out.
#[derive(Clone, Copy)]
pub struct NewContact<'a> {
    /// Their name.
    pub name: &'a str,
    /// Their address, if known.
    pub email: Option<&'a str>,
    /// Who sees them; a person at a private company is private through it.
    pub visibility: RecordVisibility,
    /// Their role at their company.
    pub role: Option<&'a str>,
    /// Their LinkedIn profile.
    pub linkedin_url: Option<&'a str>,
    /// Their numbers, with country codes.
    pub phones: &'a [String],
}

impl<'a> NewContact<'a> {
    /// A Team person with only a name and maybe an address.
    pub fn team(name: &'a str, email: Option<&'a str>) -> Self {
        Self {
            name,
            email,
            visibility: RecordVisibility::Team,
            role: None,
            linkedin_url: None,
            phones: &[],
        }
    }
}

fn present(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.trim().is_empty())
}

impl<CR, R> CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository,
    R: CompanyMetadataResolver,
{
    /// Whether a new record is kept to its creator, refused as making a
    /// record private is when the caller couldn't choose it.
    async fn created_private(
        &self,
        auth: &entity_access_core::models::EntityAccessAuth,
        visibility: RecordVisibility,
    ) -> Result<bool, CrmError> {
        match visibility {
            RecordVisibility::Team => Ok(false),
            RecordVisibility::Private => {
                crate::record_visibility::authoring_actor(&self.private_records_gate, auth).await?;
                Ok(true)
            }
        }
    }

    /// A new person's role, LinkedIn profile and numbers, checked as their
    /// own edits check them.
    async fn new_contact_fields(
        &self,
        contact: &NewContact<'_>,
    ) -> Result<crate::companies_repo::NewContactFields, CrmError> {
        let role = present(contact.role)
            .map(crate::contact_role::contact_role)
            .transpose()?;
        let linkedin_url = present(contact.linkedin_url)
            .map(crate::contact_linkedin::linkedin_profile_url)
            .transpose()?;
        let phones = crate::contact_phones::parse_contact_phones(contact.phones, &[])?;
        if !phones.is_empty() {
            self.require_phone_writes().await?;
        }
        Ok(crate::companies_repo::NewContactFields {
            role,
            linkedin_url,
            phones,
        })
    }

    pub(super) async fn create_company_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        company: NewCompany<'_>,
        id: Option<uuid::Uuid>,
        import: Option<ImportMark>,
    ) -> Result<CrmCompanyWithContacts, CrmError> {
        // An import's caller is classified from one membership read against
        // its request's team; an interactive create checks plain access.
        match &import {
            Some(mark) => self.authorize_import(access, &mark.request).await?,
            None => access.check_access(&self.companies_repository).await?,
        }
        let name = validate_display_name(company.name)?;
        let domain = company.domain.map(normalize_company_domain).transpose()?;
        let private = self
            .created_private(access.receipt().auth(), company.visibility)
            .await?;

        if let Some(domain) = &domain {
            if is_generic_email_domain(domain) {
                return Err(CrmError::InvalidRequest(
                    "generic email provider domains cannot be added as crm companies; omit the domain to create a company by name".into(),
                ));
            }
            self.ensure_domain_directory_entry(domain).await?;
        }

        let company = self
            .companies_repository
            .create_company_for_team_with_id(
                &access.team_id(),
                domain.as_deref(),
                name,
                Utc::now(),
                crate::companies_repo::ManualCreateOptions {
                    recheck_member_access: import.is_none(),
                    id,
                    import,
                    actor: access.member_user(),
                    private,
                    contact: Default::default(),
                },
            )
            .await?;
        self.records_created(vec![ChangedRecord::Company(company.company.id)]);
        Ok(company)
    }

    pub(super) async fn create_company_contact_as(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
        contact: NewContact<'_>,
        id: Option<uuid::Uuid>,
        import: Option<ImportMark>,
    ) -> Result<CrmContact, CrmError> {
        let name = validate_display_name(contact.name)?;
        let email = present(contact.email)
            .map(str::trim)
            .map(normalize_contact_email)
            .transpose()?;
        let fields = self.new_contact_fields(&contact).await?;
        let private = self
            .created_private(access.receipt().auth(), contact.visibility)
            .await?;

        let team_id = access.team_id();
        let company_id = access.company_id()?;
        let include_hidden = access.include_hidden();
        let contact = self
            .companies_repository
            .create_contact_for_company_with_id(
                crate::companies_repo::ContactCompanyTarget {
                    team_id,
                    company_id,
                    include_hidden,
                },
                email.as_deref(),
                name,
                Utc::now(),
                crate::companies_repo::ManualCreateOptions {
                    recheck_member_access: import.is_none(),
                    id,
                    import,
                    actor: access.member_user(),
                    private,
                    contact: fields,
                },
            )
            .await?;
        self.records_created(vec![ChangedRecord::Contact(contact.id)]);
        Ok(contact)
    }

    pub(super) async fn create_team_contact_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        contact: NewContact<'_>,
        id: Option<uuid::Uuid>,
        import: Option<ImportMark>,
    ) -> Result<CrmContact, CrmError> {
        // An import's caller is classified from one membership read against
        // its request's team; an interactive create checks plain access.
        match &import {
            Some(mark) => self.authorize_import(access, &mark.request).await?,
            None => access.check_access(&self.companies_repository).await?,
        }
        let name = validate_display_name(contact.name)?;
        let email = present(contact.email)
            .map(str::trim)
            .map(normalize_contact_email)
            .transpose()?;
        let fields = self.new_contact_fields(&contact).await?;
        let private = self
            .created_private(access.receipt().auth(), contact.visibility)
            .await?;

        // An address at a company's own domain files the contact under that
        // company, as email sync would. Personal and generic providers key no
        // company, so those contacts start without one.
        let company_address = email.as_deref().filter(|email| {
            email
                .split_once('@')
                .is_some_and(|(_, domain)| !is_generic_email_domain(domain))
        });
        let Some(company_address) = company_address else {
            let contact = self
                .companies_repository
                .create_contact_for_team_with_id(
                    &access.team_id(),
                    email.as_deref(),
                    name,
                    Utc::now(),
                    crate::companies_repo::ManualCreateOptions {
                        recheck_member_access: import.is_none(),
                        id,
                        import,
                        actor: access.member_user(),
                        private,
                        contact: fields,
                    },
                )
                .await?;
            self.records_created(vec![ChangedRecord::Contact(contact.id)]);
            return Ok(contact);
        };

        if let Some((_, domain)) = company_address.split_once('@') {
            self.ensure_domain_directory_entry(domain).await?;
        }
        let contact = self
            .companies_repository
            .create_contact_for_email_domain_with_id(
                &access.team_id(),
                company_address,
                name,
                Utc::now(),
                crate::companies_repo::ManualCreateOptions {
                    recheck_member_access: import.is_none(),
                    id,
                    import,
                    actor: access.member_user(),
                    private,
                    contact: fields,
                },
            )
            .await?;
        // The address's company may be new, made for it in the same write;
        // the repository doesn't say, so its viewers hear of it either way.
        self.records_created(
            contact
                .company_id
                .map(ChangedRecord::Company)
                .into_iter()
                .chain([ChangedRecord::Contact(contact.id)])
                .collect(),
        );
        Ok(contact)
    }

    pub(super) async fn create_contact_with_domain_company_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        name: &str,
        email: &str,
    ) -> Result<CrmContact, CrmError> {
        access.check_access(&self.companies_repository).await?;
        let email = normalize_contact_email(email.trim())?;
        let (_, raw_domain) = email
            .split_once('@')
            .ok_or_else(|| CrmError::InvalidRequest("contact email must contain '@'".into()))?;
        let domain = normalize_company_domain(raw_domain)?;
        if is_generic_email_domain(&domain) {
            return Err(CrmError::InvalidRequest(
                "generic email provider domains cannot be added as crm companies; omit the domain to create a company by name".into(),
            ));
        }
        let company_name = validate_display_name(&domain)?;
        let contact_name = validate_display_name(name)?;
        let (contact, company_created) = self
            .companies_repository
            .create_contact_with_domain_company(
                &access.team_id(),
                crate::companies_repo::NewDomainContact {
                    domain: &domain,
                    company_name,
                    email: &email,
                    contact_name,
                    now: Utc::now(),
                    actor: access.member_user(),
                },
            )
            .await?;
        self.records_created(
            contact
                .company_id
                .filter(|_| company_created)
                .map(ChangedRecord::Company)
                .into_iter()
                .chain([ChangedRecord::Contact(contact.id)])
                .collect(),
        );
        Ok(contact)
    }

    /// What `request`'s receipt says it made, when it made one: the record
    /// now (its merge survivor), or unavailable once deleted.
    async fn made_record(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
        record_id: uuid::Uuid,
        completed: bool,
        actor: Option<&str>,
    ) -> Result<ImportedRecord, CrmError> {
        let now = self
            .companies_repository
            .import_record_now_for_viewer(&request.team_id, kind, &record_id, actor)
            .await?;
        Ok(match now {
            Some(id) => ImportedRecord::Live {
                id,
                replayed: true,
                completed,
            },
            None => ImportedRecord::Unavailable,
        })
    }

    /// A create that failed is read again as a replay when another writer
    /// made the request's record meanwhile: its refusal (a domain or an
    /// address now held, a parent gone) or its lost stamp is about what that
    /// writer or the user did since, not about this request. Otherwise the
    /// create's own error stands.
    async fn replay_or(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
        actor: Option<&str>,
        error: CrmError,
    ) -> Result<ImportedRecord, CrmError> {
        // A membership refusal was already classified, from one read, by the
        // check that made it; another read could only relabel it.
        if matches!(error, CrmError::ImportTeamChanged | CrmError::AccessDenied) {
            return Err(error);
        }
        let made = self
            .companies_repository
            .read_import_request(request, kind)
            .await?
            .filter(|receipt| receipt.made);
        match made {
            Some(receipt) => {
                self.made_record(request, kind, receipt.record_id, receipt.completed, actor)
                    .await
            }
            None => Err(error),
        }
    }

    /// Check the request against the caller's current team and their CRM
    /// access in it. Run before anything is read or reserved, and again at
    /// the write: a caller whose membership moved to another team meanwhile
    /// gets [`CrmError::ImportTeamChanged`], while a same-team refusal stays
    /// [`CrmError::AccessDenied`].
    async fn authorize_import(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: &ImportRequest,
    ) -> Result<(), CrmError> {
        check_request_team(request, access.team_id())?;
        self.authorize_import_team(access).await
    }

    /// The membership half of [`Self::authorize_import`], for the receipt's
    /// own team.
    async fn authorize_import_team(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<(), CrmError> {
        // One read classifies a member: a second read could see a departure
        // the first did not.
        match access.member_user() {
            Some(user) => crate::auth::import_membership(
                self.companies_repository
                    .current_member_access(user)
                    .await?,
                access.team_id(),
            ),
            // A team-scoped bot or an internal caller has no membership.
            None => access.check_access(&self.companies_repository).await,
        }
    }

    /// The company or contact `record_id` an import recorded, as it is now in
    /// the receipt's team: itself, else its merge survivor; `None` once
    /// deleted. Visibility is the caller's to check.
    #[tracing::instrument(name = "crm.import.record_now", skip_all, fields(team_id = %access.team_id(), kind = kind.as_ref(), found = tracing::field::Empty))]
    pub(super) async fn imported_record_now_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        kind: ImportRecordKind,
        record_id: uuid::Uuid,
    ) -> Result<Option<uuid::Uuid>, CrmError> {
        self.authorize_import_team(access).await?;
        let now = self
            .companies_repository
            .import_record_now_for_viewer(&access.team_id(), kind, &record_id, access.member_user())
            .await?;
        tracing::Span::current().record("found", now.is_some());
        Ok(now)
    }

    #[tracing::instrument(name = "crm.import.company", skip_all, fields(team_id = %access.team_id(), request_id = %request.id, outcome = tracing::field::Empty))]
    pub(super) async fn import_company_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        name: &str,
        domain: Option<&str>,
    ) -> Result<ImportedRecord, CrmError> {
        let imported = async {
            self.authorize_import(access, &request).await?;
            let receipt = self
                .companies_repository
                .reserve_import_request(&request, ImportRecordKind::Company)
                .await?;
            if receipt.made {
                return self
                    .made_record(
                        &request,
                        ImportRecordKind::Company,
                        receipt.record_id,
                        true,
                        access.member_user(),
                    )
                    .await;
            }
            let made = self
                .create_company_as(
                    access,
                    NewCompany {
                        name,
                        domain,
                        visibility: RecordVisibility::Team,
                    },
                    Some(receipt.record_id),
                    Some(ImportMark {
                        request,
                        record_id: receipt.record_id,
                        completed: true,
                        member: access.member_user().map(str::to_owned),
                    }),
                )
                .await;
            match made {
                Ok(company) => Ok(ImportedRecord::Live {
                    id: company.company.id,
                    replayed: false,
                    completed: true,
                }),
                Err(error) => {
                    self.replay_or(
                        &request,
                        ImportRecordKind::Company,
                        access.member_user(),
                        error,
                    )
                    .await
                }
            }
        }
        .await;
        record_outcome(imported.as_ref());
        imported
    }

    #[tracing::instrument(name = "crm.import.contact", skip_all, fields(team_id = %parent.team().team_id(), request_id = %request.id, outcome = tracing::field::Empty))]
    pub(super) async fn import_contact_as(
        &self,
        parent: ImportContactParent<'_>,
        request: ImportRequest,
        name: &str,
        email: Option<&str>,
        completed: bool,
    ) -> Result<ImportedRecord, CrmError> {
        let imported = async {
            self.authorize_import(parent.team(), &request).await?;
            if let ImportContactParent::Company { company, .. } = parent
                && company.team_id() != request.team_id
            {
                return Err(CrmError::ImportTeamChanged);
            }
            let receipt = self
                .companies_repository
                .reserve_import_request(&request, ImportRecordKind::Contact)
                .await?;
            if receipt.made {
                return self
                    .made_record(
                        &request,
                        ImportRecordKind::Contact,
                        receipt.record_id,
                        receipt.completed,
                        parent.team().member_user(),
                    )
                    .await;
            }
            let mark = Some(ImportMark {
                request,
                record_id: receipt.record_id,
                completed,
                member: parent.team().member_user().map(str::to_owned),
            });
            let made = match parent {
                ImportContactParent::Company { company, .. } => {
                    self.create_company_contact_as(
                        company,
                        NewContact::team(name, email),
                        Some(receipt.record_id),
                        mark,
                    )
                    .await
                }
                ImportContactParent::Team(team) => {
                    self.create_team_contact_as(
                        team,
                        NewContact::team(name, email),
                        Some(receipt.record_id),
                        mark,
                    )
                    .await
                }
            };
            match made {
                Ok(contact) => Ok(ImportedRecord::Live {
                    id: contact.id,
                    replayed: false,
                    completed,
                }),
                Err(error) => {
                    self.replay_or(
                        &request,
                        ImportRecordKind::Contact,
                        parent.team().member_user(),
                        error,
                    )
                    .await
                }
            }
        }
        .await;
        record_outcome(imported.as_ref());
        imported
    }

    #[tracing::instrument(name = "crm.import.lookup", skip_all, fields(team_id = %access.team_id(), request_id = %request.id, kind = kind.as_ref(), outcome = tracing::field::Empty))]
    pub(super) async fn imported_record_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Option<ImportedRecord>, CrmError> {
        let found = async {
            self.authorize_import(access, &request).await?;
            let Some(receipt) = self
                .companies_repository
                .read_import_request(&request, kind)
                .await?
                .filter(|receipt| receipt.made)
            else {
                return Ok(None);
            };
            self.made_record(
                &request,
                kind,
                receipt.record_id,
                receipt.completed,
                access.member_user(),
            )
            .await
            .map(Some)
        }
        .await;
        let span = tracing::Span::current();
        match &found {
            Ok(None) => {
                span.record("outcome", "fresh");
            }
            Ok(Some(record)) => record_outcome(Ok(record)),
            Err(error) => record_outcome(Err(error)),
        }
        found
    }

    pub(super) async fn replayed_record_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Option<ImportedRecord>, CrmError> {
        check_request_team(&request, access.team_id())?;
        let Some(receipt) = self
            .companies_repository
            .read_import_request(&request, kind)
            .await?
            .filter(|receipt| receipt.made)
        else {
            return Ok(None);
        };
        self.made_record(
            &request,
            kind,
            receipt.record_id,
            receipt.completed,
            access.member_user(),
        )
        .await
        .map(Some)
    }

    #[tracing::instrument(name = "crm.import.complete", skip_all, fields(team_id = %access.team_id(), request_id = %request.id, error.kind = tracing::field::Empty))]
    pub(super) async fn complete_import_as(
        &self,
        access: &CrmTeamReceipt<MemberTeamRole>,
        request: ImportRequest,
    ) -> Result<(), CrmError> {
        let completed = async {
            self.authorize_import(access, &request).await?;
            self.companies_repository
                .complete_import_request(&request, access.member_user())
                .await
        }
        .await;
        if let Err(error) = &completed {
            tracing::Span::current().record("error.kind", error.import_error_kind());
        }
        completed
    }
}

/// Record an import's outcome on the current span, and for a failure only
/// its kind: an error's message can quote the imported record's name or
/// address.
fn record_outcome(imported: Result<&ImportedRecord, &CrmError>) {
    let span = tracing::Span::current();
    match imported {
        Ok(ImportedRecord::Live {
            replayed: false, ..
        }) => span.record("outcome", "created"),
        Ok(ImportedRecord::Live {
            completed: false, ..
        }) => span.record("outcome", "unfinished"),
        Ok(ImportedRecord::Live { .. }) => span.record("outcome", "replayed"),
        Ok(ImportedRecord::Unavailable) => span.record("outcome", "unavailable"),
        Err(error) => {
            tracing::error!(
                error.kind = error.import_error_kind(),
                "the CRM import write failed"
            );
            span.record("outcome", "failed")
        }
    };
}

/// An import request is made for one team; a caller now in another team
/// (their membership changed since the import read it) is refused rather
/// than writing that team's CRM under the other team's request.
fn check_request_team(request: &ImportRequest, team_id: uuid::Uuid) -> Result<(), CrmError> {
    if request.team_id == team_id {
        Ok(())
    } else {
        Err(CrmError::ImportTeamChanged)
    }
}
