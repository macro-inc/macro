use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use databases_core::models::{ColumnId, DatabaseId, OptionId, RowId, TableId, TableVersion};
use databases_types::DateRange;
use entity_access_core::models::AccessLevel;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use crate::{
    pipeline_workflows::{
        AddedEntries, EntryTarget, EntryUpdate, FoundEntries, PipelineEntryView, RecordEntries,
        RemovedEntries, UpdatedEntries,
    },
    pipelines::{AccessiblePipeline, Pipeline, records::PipelineRecord},
};

fn viewer() -> Viewer {
    Viewer {
        user_id: MacroUserIdStr::parse_from_str("macro|me@example.com")
            .unwrap()
            .into_owned(),
        acting_bot: None,
    }
}

fn field(name: &str, kind: FieldKind) -> PipelineField {
    PipelineField {
        id: ColumnId::generate(),
        name: name.into(),
        kind,
        multiple: false,
        options: Vec::new(),
        required: false,
        writable: true,
    }
}

fn overview(record_type: PipelineRecordType) -> PipelineOverview {
    PipelineOverview {
        pipeline: AccessiblePipeline {
            pipeline: Pipeline {
                last_activity_column_id: None,
                commercial_fields: Default::default(),
                default_currency: "USD".into(),
                id: Uuid::now_v7(),
                team_id: Uuid::now_v7(),
                user_id: "macro|me@example.com".into(),
                name: "Deals".into(),
                record_type: Some(record_type),
                database_id: DatabaseId::generate(),
                table_id: TableId::generate(),
                primary_column_id: ColumnId::generate(),
                sharing: PipelineSharing::Team,
                created_at: Utc.with_ymd_and_hms(2026, 10, 1, 0, 0, 0).unwrap(),
                trashed_at: None,
            },
            grant: AccessLevel::Owner,
        },
        views: Vec::new(),
        fields: vec![
            field("Company", FieldKind::Record(record_type)),
            PipelineField {
                options: vec![(OptionId::generate(), "Lead".into())],
                ..field("Stage", FieldKind::Select)
            },
            field("Owner", FieldKind::Person),
            field("Revenue", FieldKind::Number),
            field(
                "Proposal",
                FieldKind::Entity(databases_types::EntityKind::Document),
            ),
        ],
        version: TableVersion(1),
    }
}

fn entry(id: Uuid) -> PipelineEntryView {
    PipelineEntryView {
        currencies: Default::default(),
        entry_id: RowId::generate(),
        record: Some(PipelineRecord {
            id,
            name: None,
            detail: None,
        }),
        fields: Vec::new(),
    }
}

/// Pipelines in memory: one pipeline, entries for `present`, and a value
/// `refused` that makes any batch holding it invalid.
struct Workflows {
    overview: PipelineOverview,
    present: Vec<Uuid>,
    refused: Option<&'static str>,
    exported: Vec<PipelineEntryView>,
    created: Mutex<Vec<NewPipeline>>,
    edits: Mutex<Vec<PipelineEdit>>,
    added: Mutex<Vec<EntryAddition>>,
}

impl Workflows {
    fn new(overview: PipelineOverview) -> Self {
        Self {
            overview,
            present: Vec::new(),
            refused: None,
            exported: Vec::new(),
            created: Mutex::default(),
            edits: Mutex::default(),
            added: Mutex::default(),
        }
    }
}

impl PipelineWorkflowService for Workflows {
    async fn pipelines(&self, _: &Viewer) -> Result<Vec<PipelineOverview>, WorkflowError> {
        Ok(vec![self.overview.clone()])
    }

    async fn find(
        &self,
        _: &Viewer,
        _: Uuid,
        _: EntryQuery,
    ) -> Result<FoundEntries, WorkflowError> {
        Ok(FoundEntries {
            pipeline: self.overview.clone(),
            entries: self.exported.clone(),
            matched: self.exported.len(),
            complete: true,
            counts: Vec::new(),
            totals: Vec::new(),
        })
    }

    async fn search_entries(
        &self,
        _: &Viewer,
        _: &str,
        _: usize,
    ) -> Result<Vec<RecordEntries>, WorkflowError> {
        unimplemented!("imports never search")
    }

    async fn record_entries(
        &self,
        _: &Viewer,
        records: &[Uuid],
    ) -> Result<Vec<RecordEntries>, WorkflowError> {
        Ok(vec![RecordEntries {
            pipeline: self.overview.pipeline.clone(),
            entries: self
                .present
                .iter()
                .filter(|id| records.contains(id))
                .map(|id| entry(*id))
                .collect(),
        }])
    }

    async fn add(
        &self,
        _: &Viewer,
        _: Uuid,
        additions: Vec<EntryAddition>,
        allow_duplicates: bool,
    ) -> Result<AddedEntries, WorkflowError> {
        assert!(allow_duplicates, "imports keep every row of a new record");
        let refused = self.refused.is_some_and(|value| {
            additions.iter().any(|addition| {
                addition
                    .set
                    .iter()
                    .any(|(_, input)| *input == FieldInput::One(value.into()))
            })
        });
        if refused {
            return Err(WorkflowError::Invalid("\"Revenue\" takes a number.".into()));
        }
        let added = additions
            .iter()
            .map(|addition| match addition.record {
                Some(RecordTarget::Id(id)) => entry(id),
                _ => unreachable!("imports add records by id"),
            })
            .collect();
        self.added.lock().unwrap().extend(additions);
        Ok(AddedEntries {
            added,
            already_present: Vec::new(),
            version: None,
        })
    }

    async fn update(
        &self,
        _: &Viewer,
        _: Uuid,
        _: Vec<EntryUpdate>,
        _: Option<TableVersion>,
    ) -> Result<UpdatedEntries, WorkflowError> {
        unimplemented!("imports never update")
    }

    async fn remove(
        &self,
        _: &Viewer,
        _: Uuid,
        _: Vec<EntryTarget>,
    ) -> Result<RemovedEntries, WorkflowError> {
        unimplemented!("imports never remove")
    }

    async fn create(
        &self,
        _: &Viewer,
        input: NewPipeline,
    ) -> Result<PipelineOverview, WorkflowError> {
        let mut overview = self.overview.clone();
        overview.pipeline.pipeline.name = input.name.clone();
        self.created.lock().unwrap().push(input);
        Ok(overview)
    }

    async fn edit(
        &self,
        _: &Viewer,
        _: Uuid,
        edit: PipelineEdit,
    ) -> Result<PipelineOverview, WorkflowError> {
        self.edits.lock().unwrap().push(edit);
        Ok(self.overview.clone())
    }
}

/// A team CRM in memory: companies by domain, contacts by email.
#[derive(Default)]
struct Records {
    domains: HashMap<String, Uuid>,
    contacts: HashMap<String, Uuid>,
    ambiguous_contacts: HashSet<String>,
    unavailable_contacts: HashSet<String>,
    reserved_contacts: HashSet<String>,
    refused_domains: HashSet<String>,
    contended_domains: Mutex<HashSet<String>>,
    persistent_contended_domains: HashSet<String>,
    company_attempts: Mutex<HashMap<String, usize>>,
    contact_attempts: Mutex<HashMap<String, usize>>,
    atomic_attempts: Mutex<HashMap<String, usize>>,
    transient_hidden_domains: Mutex<HashSet<String>>,
    domain_batches: Mutex<Vec<Vec<String>>>,
    companies_created: Mutex<Vec<String>>,
    contacts_created: Mutex<Vec<(Uuid, String)>>,
    phones: Mutex<Vec<(Uuid, phone_number::PhoneNumber)>>,
    phone_numbers_disabled: bool,
    phone_rollout_unreadable: bool,
}

impl TransferRecords for Records {
    async fn phone_numbers_enabled(&self) -> Result<bool, CrmError> {
        if self.phone_rollout_unreadable {
            return Err(CrmError::ContactPhonesAvailabilityUnknown);
        }
        Ok(!self.phone_numbers_disabled)
    }

    async fn add_contact_phones(
        &self,
        _: &Viewer,
        phones: &[(Uuid, phone_number::PhoneNumber)],
    ) -> Result<u64, TransferError> {
        self.phones.lock().unwrap().extend_from_slice(phones);
        Ok(phones.len() as u64)
    }

    async fn company_domains_for(
        &self,
        _: &Viewer,
        domains: &[String],
    ) -> Result<HashMap<String, Uuid>, TransferError> {
        self.domain_batches.lock().unwrap().push(domains.to_vec());
        Ok(domains
            .iter()
            .filter_map(|domain| self.domains.get(domain).map(|id| (domain.clone(), *id)))
            .collect())
    }

    async fn create_company(
        &self,
        _: &Viewer,
        name: &str,
        domain: &str,
    ) -> Result<Created, TransferError> {
        *self
            .company_attempts
            .lock()
            .unwrap()
            .entry(domain.to_owned())
            .or_default() += 1;
        if let Err(CrmError::InvalidRequest(reason)) = crate::service::validate_display_name(name) {
            return Ok(Created::Refused(reason));
        }
        if self.refused_domains.contains(domain) {
            return Ok(Created::DomainRefused(
                "the team already tracks this domain on a hidden company".to_owned(),
            ));
        }
        if self.persistent_contended_domains.contains(domain)
            || self.contended_domains.lock().unwrap().remove(domain)
        {
            return Ok(Created::Contended(CrmError::Contended.to_string()));
        }
        if self.transient_hidden_domains.lock().unwrap().remove(domain) {
            return Ok(Created::Exists);
        }
        if domain.len() > 253 {
            return Ok(Created::DomainRefused("domain is too long".into()));
        }
        if domain == "gmail.com" {
            return Ok(Created::DomainRefused(
                "gmail.com is a personal email domain".into(),
            ));
        }
        let mut created = self.companies_created.lock().unwrap();
        if created.iter().any(|known| known == domain) {
            return Ok(Created::Exists);
        }
        created.push(domain.to_owned());
        Ok(Created::New(Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            domain.as_bytes(),
        )))
    }

    async fn contact(&self, _: &Viewer, email: &str) -> Result<Option<Uuid>, TransferError> {
        if self.ambiguous_contacts.contains(email) {
            return Err(CrmError::InvalidRequest(
                "Multiple contacts use this email. Select a contact by ID instead.".into(),
            )
            .into());
        }
        if self.unavailable_contacts.contains(email) {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!("lookup unavailable")).into());
        }
        Ok(self.contacts.get(email).copied())
    }

    async fn create_contact(
        &self,
        _: &Viewer,
        company: Uuid,
        name: &str,
        email: &str,
    ) -> Result<Created, TransferError> {
        let domain = email_domain(email).unwrap_or_default();
        *self
            .contact_attempts
            .lock()
            .unwrap()
            .entry(domain.to_owned())
            .or_default() += 1;
        if self.persistent_contended_domains.contains(domain)
            || self.contended_domains.lock().unwrap().remove(domain)
        {
            return Ok(Created::Contended(CrmError::Contended.to_string()));
        }
        if let Err(CrmError::InvalidRequest(reason)) = crate::service::validate_display_name(name) {
            return Ok(Created::Refused(reason));
        }
        if self.reserved_contacts.contains(email) {
            return Ok(Created::Exists);
        }
        self.contacts_created
            .lock()
            .unwrap()
            .push((company, email.to_owned()));
        Ok(Created::New(Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            email.as_bytes(),
        )))
    }

    async fn create_contact_with_company(
        &self,
        viewer: &Viewer,
        name: &str,
        email: &str,
    ) -> Result<ContactWithCompanyCreated, TransferError> {
        let domain = email_domain(email).unwrap_or_default();
        *self
            .atomic_attempts
            .lock()
            .unwrap()
            .entry(domain.to_owned())
            .or_default() += 1;
        if self.refused_domains.contains(domain) {
            return Ok(ContactWithCompanyCreated::DomainRefused(
                "the team already tracks this domain on a hidden company".to_owned(),
            ));
        }
        if self.persistent_contended_domains.contains(domain)
            || self.contended_domains.lock().unwrap().remove(domain)
        {
            return Ok(ContactWithCompanyCreated::Contended(
                CrmError::Contended.to_string(),
            ));
        }
        if let Err(CrmError::InvalidRequest(reason)) = crate::service::validate_display_name(name) {
            return Ok(ContactWithCompanyCreated::ContactRefused(reason));
        }
        if self.reserved_contacts.contains(email) {
            return Ok(ContactWithCompanyCreated::ContactExists);
        }
        let company_id = match self.create_company(viewer, domain, domain).await? {
            Created::New(id) => id,
            Created::Exists => {
                return Ok(ContactWithCompanyCreated::DomainRefused(
                    "the team already tracks this domain on a hidden company".into(),
                ));
            }
            Created::DomainRefused(reason) | Created::Refused(reason) => {
                return Ok(ContactWithCompanyCreated::DomainRefused(reason));
            }
            Created::Contended(reason) => {
                return Ok(ContactWithCompanyCreated::Contended(reason));
            }
        };
        match self.create_contact(viewer, company_id, name, email).await? {
            Created::New(contact_id) => Ok(ContactWithCompanyCreated::New {
                contact_id,
                company_id,
            }),
            Created::Exists => Ok(ContactWithCompanyCreated::ContactExists),
            Created::Contended(reason) => Ok(ContactWithCompanyCreated::Contended(reason)),
            Created::Refused(reason) | Created::DomainRefused(reason) => {
                Ok(ContactWithCompanyCreated::ContactRefused(reason))
            }
        }
    }
}

/// Files in memory: `file` to read, and what was saved.
#[derive(Default)]
struct Files {
    file: Option<CsvFile>,
    saved: Mutex<Vec<(String, String)>>,
}

impl CsvFiles for Files {
    async fn read(&self, _: &Viewer, _: Uuid) -> Result<CsvFile, TransferError> {
        self.file
            .clone()
            .ok_or_else(|| TransferError::File("no such file".into()))
    }

    async fn save(&self, _: &Viewer, name: &str, text: String) -> Result<Uuid, TransferError> {
        self.saved.lock().unwrap().push((name.to_owned(), text));
        Ok(Uuid::nil())
    }
}

fn id_of(domain: &str) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_DNS, domain.as_bytes())
}

#[tokio::test]
async fn a_companies_export_restores_stage_and_owner_on_a_new_private_pipeline() {
    let acme = Uuid::now_v7();
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(overview(PipelineRecordType::Company))),
        Records {
            domains: HashMap::from([("acme.com".to_owned(), acme)]),
            ..Records::default()
        },
        Files {
            file: Some(CsvFile {
                name: "Macro Customers Oct 16 2026".into(),
                text: "Company,Domains,Stage,Owner,Revenue,Last interaction\n\
                       Acme,acme.com,Lead,,,2026-10-16\n\
                       Beta,beta.io,Churned,jane@macro.com,,2026-10-15\n\
                       Gamma,gamma.dev,,,,2026-10-14\n\
                       Gmail,gmail.com,Lead,,,2026-10-13\n"
                    .into(),
            }),
            ..Files::default()
        },
    );
    let outcome = service
        .import_companies(&viewer(), CsvInput::File(Uuid::nil()), None)
        .await
        .unwrap();
    assert_eq!((outcome.created, outcome.existing), (2, 1));
    assert_eq!(outcome.failed.len(), 1);
    assert_eq!(outcome.failed[0].key, "gmail.com");

    let created = service.workflows.created.lock().unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].name, "Macro Customers Oct 16 2026");
    assert_eq!(created[0].sharing, PipelineSharing::Private);

    let pipeline = outcome.pipeline.unwrap();
    assert_eq!(pipeline.added, 2);
    assert_eq!(pipeline.filled_fields, ["Stage", "Owner"]);
    assert_eq!(pipeline.unresolved.len(), 1);
    assert_eq!(
        pipeline.added_options,
        [("Stage".to_owned(), vec!["Churned".to_owned()])]
    );
    let added = service.workflows.added.lock().unwrap();
    assert_eq!(added[0].record, Some(RecordTarget::Id(acme)));
    assert_eq!(
        added[0].set,
        [("Stage".to_owned(), FieldInput::One("Lead".into()))]
    );
    assert_eq!(added[1].record, Some(RecordTarget::Id(id_of("beta.io"))));
    assert_eq!(
        added[1].set,
        [
            ("Stage".to_owned(), FieldInput::One("Churned".into())),
            ("Owner".to_owned(), FieldInput::One("jane@macro.com".into())),
        ]
    );
}

#[tokio::test]
async fn a_companies_csv_without_pipeline_values_makes_no_pipeline() {
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(overview(PipelineRecordType::Company))),
        Records::default(),
        Files::default(),
    );
    let outcome = service
        .import_companies(
            &viewer(),
            CsvInput::Text("name,website\nAcme,https://www.acme.com/\nNo domain,\n".into()),
            None,
        )
        .await
        .unwrap();
    assert_eq!((outcome.created, outcome.skipped_rows), (1, 1));
    assert!(outcome.pipeline.is_none());
    assert!(service.workflows.created.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_pipeline_import_skips_present_records_keeps_new_deals_and_isolates_bad_rows() {
    let acme = Uuid::now_v7();
    let mut workflows = Workflows::new(overview(PipelineRecordType::Company));
    workflows.present = vec![acme];
    workflows.refused = Some("lots");
    let pipeline = workflows.overview.pipeline.pipeline.id;
    let service = CrmTransferServiceImpl::new(
        Arc::new(workflows),
        Records {
            domains: HashMap::from([("acme.com".to_owned(), acme)]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Company,Domain,Stage,Revenue,Proposal,Notes\n\
                 Acme,acme.com,Lead,10,doc-1,\n\
                 Beta,beta.io,Lead,20,,first deal\n\
                 Beta,beta.io,Lead,30,,second deal\n\
                 Delta,delta.dev,Lead,lots,,\n"
                    .into(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(outcome.already_present, 1);
    assert_eq!(outcome.added, 2);
    assert_eq!(outcome.created_records, 2);
    assert_eq!(outcome.invalid.len(), 1);
    assert_eq!(outcome.invalid[0].key, "delta.dev");
    assert_eq!(outcome.filled_fields, ["Stage", "Revenue"]);
    assert_eq!(outcome.ignored_columns, ["Proposal", "Notes"]);
    assert!(outcome.added_options.is_empty());
}

#[tokio::test]
async fn a_rejected_currency_row_does_not_add_its_stage_option() {
    let mut workflows = Workflows::new(overview(PipelineRecordType::Company));
    let currency = PipelineField {
        options: vec![
            (OptionId::generate(), "USD".into()),
            (OptionId::generate(), "EUR".into()),
        ],
        ..field("Revenue currency", FieldKind::Select)
    };
    workflows
        .overview
        .pipeline
        .pipeline
        .commercial_fields
        .money
        .push(crate::pipeline_commercial::MoneyColumn {
            amount: workflows.overview.fields[3].id,
            currency: currency.id,
        });
    workflows.overview.fields.push(currency);
    workflows.refused = Some("XYZ");
    let pipeline = workflows.overview.pipeline.pipeline.id;
    let service = CrmTransferServiceImpl::new(
        Arc::new(workflows),
        Records {
            domains: HashMap::from([
                ("valid.example".into(), Uuid::now_v7()),
                ("invalid.example".into(), Uuid::now_v7()),
            ]),
            ..Records::default()
        },
        Files::default(),
    );

    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Company,Domain,Stage,Revenue currency\n\
                 Valid,valid.example,Qualified,USD\n\
                 Invalid,invalid.example,Do not add,XYZ\n"
                    .into(),
            ),
        )
        .await
        .unwrap();

    assert_eq!(outcome.added, 1);
    assert_eq!(outcome.invalid.len(), 1);
    assert_eq!(outcome.invalid[0].key, "invalid.example");
    assert_eq!(
        outcome.added_options,
        [("Stage".into(), vec!["Qualified".into()])]
    );
    let edits = service.workflows.edits.lock().unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].add_options,
        [("Stage".into(), vec!["Qualified".into()])]
    );
}

#[tokio::test]
async fn blank_commercial_values_use_defaults_without_skipping_stage_options() {
    let mut workflows = Workflows::new(overview(PipelineRecordType::Company));
    let outcome = PipelineField {
        options: vec![
            (OptionId::generate(), "Open".into()),
            (OptionId::generate(), "Won".into()),
            (OptionId::generate(), "Lost".into()),
        ],
        ..field("Outcome", FieldKind::Select)
    };
    workflows
        .overview
        .pipeline
        .pipeline
        .commercial_fields
        .outcome = Some(outcome.id);
    workflows.overview.fields.push(outcome);

    let currency = PipelineField {
        options: vec![
            (OptionId::generate(), "USD".into()),
            (OptionId::generate(), "EUR".into()),
        ],
        ..field("Revenue currency", FieldKind::Select)
    };
    workflows
        .overview
        .pipeline
        .pipeline
        .commercial_fields
        .money
        .push(crate::pipeline_commercial::MoneyColumn {
            amount: workflows.overview.fields[3].id,
            currency: currency.id,
        });
    workflows.overview.fields.push(currency);

    let pipeline = workflows.overview.pipeline.pipeline.id;
    let service = CrmTransferServiceImpl::new(
        Arc::new(workflows),
        Records {
            domains: HashMap::from([
                ("no-outcome.example".into(), Uuid::now_v7()),
                ("no-currency.example".into(), Uuid::now_v7()),
            ]),
            ..Records::default()
        },
        Files::default(),
    );

    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Company,Domain,Stage,Outcome,Revenue,Revenue currency\n\
                 No outcome,no-outcome.example,Prospect,,10,EUR\n\
                 No currency,no-currency.example,New lead,Won,20,   \n"
                    .into(),
            ),
        )
        .await
        .unwrap();

    assert_eq!(outcome.added, 2);
    assert!(outcome.invalid.is_empty());
    assert_eq!(
        outcome.added_options,
        [("Stage".into(), vec!["Prospect".into(), "New lead".into()])]
    );
    let additions = service.workflows.added.lock().unwrap();
    assert_eq!(additions.len(), 2);
    assert!(!additions.iter().any(|addition| {
        addition.set.iter().any(|(name, value)| {
            matches!(name.as_str(), "Outcome" | "Revenue currency")
                && *value == FieldInput::One(String::new())
        })
    }));
    assert!(
        additions[0]
            .set
            .contains(&("Revenue currency".into(), FieldInput::One("EUR".into())))
    );
    assert!(
        additions[1]
            .set
            .contains(&("Outcome".into(), FieldInput::One("Won".into())))
    );
}

#[tokio::test]
async fn new_contacts_at_one_new_domain_share_one_new_company() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let known = Uuid::now_v7();
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            contacts: HashMap::from([("ana@acme.com".to_owned(), known)]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Contact,Email\nJane,jane@beta.io\nRaj,raj@beta.io\nAna,ana@acme.com\n".into(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(outcome.added, 3);
    assert!(outcome.unresolved.is_empty(), "{:?}", outcome.unresolved);
    assert_eq!(
        *service.records.companies_created.lock().unwrap(),
        ["beta.io"]
    );
    let mut created = service.records.contacts_created.lock().unwrap().clone();
    created.sort();
    assert_eq!(
        created,
        [
            (id_of("beta.io"), "jane@beta.io".to_owned()),
            (id_of("beta.io"), "raj@beta.io".to_owned()),
        ]
    );
}

#[tokio::test]
async fn ambiguous_contacts_are_unresolved_without_blocking_other_csv_rows() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let known = Uuid::now_v7();
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            contacts: HashMap::from([("existing@example.com".into(), known)]),
            ambiguous_contacts: HashSet::from(["shared@ambiguous.example.com".into()]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Contact,Email\n\
                 Shared,shared@ambiguous.example.com\n\
                 Existing,existing@example.com\n\
                 New,new@new.example.com\n\
                 Shared again,shared@ambiguous.example.com\n"
                    .into(),
            ),
        )
        .await
        .unwrap();

    assert_eq!((outcome.added, outcome.created_records), (2, 1));
    assert_eq!(
        outcome.unresolved,
        [SkippedRecord {
            key: "shared@ambiguous.example.com".into(),
            reason: "Multiple contacts use this email. Select a contact by ID instead.".into(),
        }]
    );
    assert_eq!(
        *service.records.companies_created.lock().unwrap(),
        ["new.example.com"]
    );
    assert_eq!(
        *service.records.contacts_created.lock().unwrap(),
        [(id_of("new.example.com"), "new@new.example.com".into())]
    );
    let added = service.workflows.added.lock().unwrap();
    assert_eq!(added[0].record, Some(RecordTarget::Id(known)));
    assert_eq!(
        added[1].record,
        Some(RecordTarget::Id(Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            b"new@new.example.com"
        )))
    );
}

#[tokio::test]
async fn contact_lookup_storage_failure_stops_import_before_creating_records() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            unavailable_contacts: HashSet::from(["unavailable@example.com".into()]),
            ..Records::default()
        },
        Files::default(),
    );
    let error = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Contact,Email\nNew,new@new.example.com\nUnavailable,unavailable@example.com\n"
                    .into(),
            ),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        TransferError::Crm(CrmError::StorageLayerError(_))
    ));
    assert!(service.records.companies_created.lock().unwrap().is_empty());
    assert!(service.records.contacts_created.lock().unwrap().is_empty());
    assert!(service.workflows.added.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_export_writes_people_as_emails_and_reimports() {
    let mut workflows = Workflows::new(overview(PipelineRecordType::Company));
    let currency = PipelineField {
        options: vec![
            (OptionId::generate(), "EUR".into()),
            (OptionId::generate(), "USD".into()),
        ],
        ..field("Revenue currency", FieldKind::Select)
    };
    workflows
        .overview
        .pipeline
        .pipeline
        .commercial_fields
        .money
        .push(crate::pipeline_commercial::MoneyColumn {
            amount: workflows.overview.fields[3].id,
            currency: currency.id,
        });
    workflows.overview.fields.push(currency);
    workflows
        .overview
        .fields
        .push(field("Contract period", FieldKind::DateRange));
    workflows.exported = vec![PipelineEntryView {
        currencies: Default::default(),
        entry_id: RowId::generate(),
        record: Some(PipelineRecord {
            id: Uuid::now_v7(),
            name: Some("=Acme".into()),
            detail: Some("acme.com".into()),
        }),
        fields: vec![
            ("Stage".into(), FieldValue::Labels(vec!["Lead".into()])),
            (
                "Owner".into(),
                FieldValue::References(vec!["macro|jane@macro.com".into()]),
            ),
            ("Revenue".into(), FieldValue::Number(48000.1234)),
            (
                "Revenue currency".into(),
                FieldValue::Labels(vec!["EUR".into()]),
            ),
            (
                "Contract period".into(),
                FieldValue::DateRange(DateRange {
                    start: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
                    end: Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap(),
                }),
            ),
        ],
    }];
    let pipeline = workflows.overview.pipeline.pipeline.id;
    let service =
        CrmTransferServiceImpl::new(Arc::new(workflows), Records::default(), Files::default());
    let export = service.export_pipeline(&viewer(), pipeline).await.unwrap();
    assert_eq!((export.rows, export.complete), (1, true));
    let saved = service.files.saved.lock().unwrap().clone();
    assert_eq!(saved[0].0, "Deals");
    assert_eq!(
        saved[0].1,
        "Company,Domain,Stage,Owner,Revenue,Proposal,Revenue currency,Contract period\n'=Acme,acme.com,Lead,jane@macro.com,48000.1234,,EUR,2026-11-01T00:00:00Z/2026-11-30T00:00:00Z\n"
    );
    let table = parse_csv(&saved[0].1).unwrap();
    let rows = record_rows(&table, PipelineRecordType::Company, false).unwrap();
    assert_eq!(rows.rows[0].name, "=Acme");
    service
        .import_to_pipeline(&viewer(), pipeline, CsvInput::Text(saved[0].1.clone()))
        .await
        .unwrap();
    let added = service.workflows.added.lock().unwrap();
    assert!(
        added[0]
            .set
            .contains(&("Revenue".into(), FieldInput::One("48000.1234".into())))
    );
    assert!(
        added[0]
            .set
            .contains(&("Revenue currency".into(), FieldInput::One("EUR".into())))
    );
    assert!(added[0].set.contains(&(
        "Contract period".into(),
        FieldInput::One("2026-11-01T00:00:00Z/2026-11-30T00:00:00Z".into())
    )));
}

#[tokio::test]
async fn a_generic_pipeline_exports_its_fields_and_refuses_a_record_import() {
    let mut generic = overview(PipelineRecordType::Company);
    generic.pipeline.pipeline.record_type = None;
    generic.fields = vec![field("Name", FieldKind::Text)];
    let id = generic.pipeline.pipeline.id;
    let mut workflows = Workflows::new(generic);
    workflows.exported = vec![PipelineEntryView {
        entry_id: RowId::generate(),
        record: None,
        fields: vec![("Name".into(), FieldValue::Text("Launch site".into()))],
        currencies: Default::default(),
    }];
    let service =
        CrmTransferServiceImpl::new(Arc::new(workflows), Records::default(), Files::default());

    let refused = service
        .import_to_pipeline(&viewer(), id, CsvInput::Text("Name\nLaunch site\n".into()))
        .await;
    assert!(matches!(refused, Err(TransferError::Invalid(_))));
    assert!(service.workflows.added.lock().unwrap().is_empty());

    service.export_pipeline(&viewer(), id).await.unwrap();
    let saved = service.files.saved.lock().unwrap();
    let (_, csv) = saved.last().unwrap();
    assert_eq!(
        csv.trim_start_matches('\u{feff}').trim(),
        "Name\nLaunch site"
    );
}

#[tokio::test]
async fn csv_phones_are_added_to_existing_people_without_becoming_entry_fields() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let known = Uuid::now_v7();
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            contacts: HashMap::from([("person@example.com".to_owned(), known)]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Email,Phone,Mobile\nperson@example.com,+1 (202) 555-0143; invalid,+12025550144\n"
                    .into(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(outcome.added, 1);
    assert_eq!(outcome.invalid_cells, 1);
    assert!(outcome.ignored_columns.is_empty());
    assert_eq!(
        *service.records.phones.lock().unwrap(),
        [
            (
                known,
                phone_number::PhoneNumber::parse("+12025550143").unwrap()
            ),
            (
                known,
                phone_number::PhoneNumber::parse("+12025550144").unwrap()
            )
        ]
    );
    assert!(service.workflows.added.lock().unwrap()[0].set.is_empty());
}

#[tokio::test]
async fn csv_phone_columns_remain_pipeline_fields_when_rollout_is_off() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    contacts.fields.push(field("Phone", FieldKind::Text));
    let pipeline = contacts.pipeline.pipeline.id;
    let known = Uuid::now_v7();
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            contacts: HashMap::from([("person@example.com".to_owned(), known)]),
            phone_numbers_disabled: true,
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text("Email,Phone\nperson@example.com,+12025550143\n".into()),
        )
        .await
        .unwrap();
    assert_eq!(outcome.added, 1);
    assert_eq!(outcome.invalid_cells, 0);
    assert_eq!(outcome.filled_fields, ["Phone"]);
    assert!(service.records.phones.lock().unwrap().is_empty());
    assert_eq!(service.workflows.added.lock().unwrap()[0].set.len(), 1);
}

#[tokio::test]
async fn csv_phone_columns_ask_for_a_retry_before_writing_when_the_rollout_is_unreadable() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    contacts.fields.push(field("Phone", FieldKind::Text));
    let pipeline = contacts.pipeline.pipeline.id;
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            phone_rollout_unreadable: true,
            ..Records::default()
        },
        Files::default(),
    );
    let error = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text("Email,Phone\nnew@example.com,+12025550143\n".into()),
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        TransferError::Crm(CrmError::ContactPhonesAvailabilityUnknown)
    ));
    assert_eq!(error.import_error_kind(), "unavailable");
    assert!(service.records.contacts_created.lock().unwrap().is_empty());
    assert!(service.records.phones.lock().unwrap().is_empty());
    assert!(service.workflows.added.lock().unwrap().is_empty());

    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text("Email\nnew@example.com\n".into()),
        )
        .await
        .expect("a CSV without phone columns doesn't need the rollout");
    assert_eq!(outcome.added, 1);
}

#[tokio::test]
async fn a_refused_domain_keeps_other_csv_rows_importable() {
    let overlong = format!("{}.example.com", "a".repeat(250));
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(overview(PipelineRecordType::Company))),
        Records {
            refused_domains: HashSet::from(["refused.example.com".to_owned()]),
            contended_domains: Mutex::new(HashSet::from(["busy.example.com".to_owned()])),
            ..Records::default()
        },
        Files {
            file: Some(CsvFile {
                name: "[dev-verify] companies".into(),
                text: format!(
                    "Company,Domains,Stage\n\
                     [dev-verify] withheld,refused.example.com,Lead\n\
                     [dev-verify] overlong,{overlong},Lead\n\
                     [dev-verify] busy,busy.example.com,Lead\n\
                     [dev-verify] visible,team.example.com,Qualified\n"
                ),
            }),
            ..Files::default()
        },
    );
    let result = service
        .import_companies(&viewer(), CsvInput::File(Uuid::nil()), None)
        .await
        .unwrap();
    assert_eq!((result.created, result.existing), (1, 0));
    assert_eq!(result.failed.len(), 3);
    let failed_keys: Vec<&str> = result.failed.iter().map(|r| r.key.as_str()).collect();
    assert!(failed_keys.contains(&"refused.example.com"));
    assert!(failed_keys.contains(&overlong.as_str()));
    assert!(failed_keys.contains(&"busy.example.com"));
    let attempts = service.records.company_attempts.lock().unwrap().clone();
    // Domain-level refusals are cached across passes; transient contention is
    // attempt-specific so the pipeline pass can succeed once contention clears.
    assert_eq!(attempts.get("refused.example.com").copied(), Some(1));
    assert_eq!(attempts.get(overlong.as_str()).copied(), Some(1));
    assert_eq!(attempts.get("busy.example.com").copied(), Some(2));
    assert_eq!(
        *service.records.companies_created.lock().unwrap(),
        ["team.example.com", "busy.example.com"]
    );
    assert_eq!(service.records.domain_batches.lock().unwrap().len(), 1);
    let pipeline = result.pipeline.expect("valid row should fill pipeline");
    assert_eq!((pipeline.added, pipeline.created_records), (2, 1));
    let unresolved_keys: Vec<&str> = pipeline.unresolved.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(unresolved_keys, [overlong.as_str(), "refused.example.com"]);
}

#[tokio::test]
async fn company_name_refusal_does_not_poison_domain_for_later_valid_row() {
    let overlong_name = "a".repeat(201);
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(overview(PipelineRecordType::Company))),
        Records::default(),
        Files {
            file: Some(CsvFile {
                name: "[dev-verify] company names".into(),
                text: format!(
                    "Company,Domains,Stage\n\
                     {overlong_name},shared-new.example.com,\n\
                     [dev-verify] valid,shared-new.example.com,Lead\n"
                ),
            }),
            ..Files::default()
        },
    );
    let outcome = service
        .import_companies(&viewer(), CsvInput::File(Uuid::nil()), None)
        .await
        .unwrap();

    // Pass 1 fails on row 1's overlong name, without caching a domain refusal.
    assert_eq!(outcome.created, 0);
    assert_eq!(
        outcome.failed,
        [SkippedRecord {
            key: "shared-new.example.com".into(),
            reason: "name is too long".into(),
        }]
    );
    // Pass 2 tries row 2's valid name, creates the company, and adds the entry.
    let pipeline = outcome.pipeline.expect("pipeline pass should run");
    assert_eq!((pipeline.added, pipeline.created_records), (1, 1));
    assert!(pipeline.unresolved.is_empty());
    assert_eq!(
        service
            .records
            .company_attempts
            .lock()
            .unwrap()
            .get("shared-new.example.com")
            .copied(),
        Some(2)
    );
    assert_eq!(
        *service.records.companies_created.lock().unwrap(),
        ["shared-new.example.com"]
    );
}

#[tokio::test]
async fn unresolved_domain_contention_is_bounded_without_blocking_other_domains_or_unused_emails() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let overlong_name = "a".repeat(201);

    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            persistent_contended_domains: HashSet::from(["contended.example.com".into()]),
            reserved_contacts: HashSet::from(["reserved@mixed.example.com".into()]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(format!(
                "Contact,Email\n\
                 First Busy,one@contended.example.com\n\
                 Second Busy,two@contended.example.com\n\
                 Third Busy,three@contended.example.com\n\
                 Reserved,reserved@mixed.example.com\n\
                 {overlong_name},badname@mixed.example.com\n\
                 Unused Valid,unused@mixed.example.com\n\
                 Healthy,ok@healthy.example.com\n"
            )),
        )
        .await
        .unwrap();

    assert_eq!((outcome.added, outcome.created_records), (2, 2));
    let attempts = service.records.atomic_attempts.lock().unwrap().clone();
    // Contended domain waits on the lock only once across its three rows.
    assert_eq!(attempts.get("contended.example.com").copied(), Some(1));
    // Reserved and bad-name rows do not exhaust the domain's retry budget.
    assert_eq!(attempts.get("mixed.example.com").copied(), Some(3));
    assert_eq!(attempts.get("healthy.example.com").copied(), Some(1));

    let contended_reason = CrmError::Contended.to_string();
    assert_eq!(
        outcome.unresolved,
        [
            SkippedRecord {
                key: "badname@mixed.example.com".into(),
                reason: "name is too long".into(),
            },
            SkippedRecord {
                key: "one@contended.example.com".into(),
                reason: contended_reason.clone(),
            },
            SkippedRecord {
                key: "reserved@mixed.example.com".into(),
                reason: "the contact exists where the user cannot see it".into(),
            },
            SkippedRecord {
                key: "three@contended.example.com".into(),
                reason: contended_reason.clone(),
            },
            SkippedRecord {
                key: "two@contended.example.com".into(),
                reason: contended_reason,
            },
        ]
    );
}

#[tokio::test]
async fn reserved_contact_at_untracked_domain_leaves_no_orphan_company() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let known = Uuid::now_v7();

    // A reserved address on an untracked domain must leave neither a company
    // nor a contact behind while still reusing visible contacts and creating
    // both records for an unused address on another (or the same) domain.
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            contacts: HashMap::from([("known@acme.example.com".into(), known)]),
            reserved_contacts: HashSet::from([
                "reserved@orphan.example.com".into(),
                "reserved@shared.example.com".into(),
            ]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(
                "Contact,Email\n\
                 Reserved Only,reserved@orphan.example.com\n\
                 Known,known@acme.example.com\n\
                 Reserved Shared,reserved@shared.example.com\n\
                 Unused Shared,unused@shared.example.com\n"
                    .into(),
            ),
        )
        .await
        .unwrap();

    assert_eq!((outcome.added, outcome.created_records), (2, 1));
    assert_eq!(
        outcome.unresolved,
        [
            SkippedRecord {
                key: "reserved@orphan.example.com".into(),
                reason: "the contact exists where the user cannot see it".into(),
            },
            SkippedRecord {
                key: "reserved@shared.example.com".into(),
                reason: "the contact exists where the user cannot see it".into(),
            },
        ]
    );
    // `orphan.example.com` was never created; `shared.example.com` was created
    // once for the valid row only.
    assert_eq!(
        *service.records.companies_created.lock().unwrap(),
        ["shared.example.com"]
    );
    assert_eq!(
        *service.records.contacts_created.lock().unwrap(),
        [(
            id_of("shared.example.com"),
            "unused@shared.example.com".into()
        )]
    );
}

#[tokio::test]
async fn hidden_company_domain_conflict_stays_retryable_on_pipeline_pass() {
    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(overview(PipelineRecordType::Company))),
        Records {
            transient_hidden_domains: Mutex::new(HashSet::from([
                "freed-before-pipeline.example.com".into(),
            ])),
            ..Records::default()
        },
        Files {
            file: Some(CsvFile {
                name: "[dev-verify] transient hidden".into(),
                text: "Company,Domains,Stage\n\
                       [dev-verify] freed,freed-before-pipeline.example.com,Lead\n"
                    .into(),
            }),
            ..Files::default()
        },
    );
    let outcome = service
        .import_companies(&viewer(), CsvInput::File(Uuid::nil()), None)
        .await
        .unwrap();

    assert_eq!((outcome.created, outcome.existing), (0, 0));
    assert_eq!(
        outcome.failed,
        [SkippedRecord {
            key: "freed-before-pipeline.example.com".into(),
            reason: "the team already tracks this domain on a hidden company".into(),
        }]
    );
    let pipeline = outcome.pipeline.expect("pipeline pass should retry Exists");
    assert_eq!((pipeline.added, pipeline.created_records), (1, 1));
    assert!(pipeline.unresolved.is_empty());
    assert_eq!(
        service
            .records
            .company_attempts
            .lock()
            .unwrap()
            .get("freed-before-pipeline.example.com")
            .copied(),
        Some(2)
    );
}

#[tokio::test]
async fn known_company_domain_contention_is_bounded_without_charging_row_refusals() {
    let mut contacts = overview(PipelineRecordType::Contact);
    contacts.fields[0].name = "Contact".into();
    let pipeline = contacts.pipeline.pipeline.id;
    let busy_co = Uuid::now_v7();
    let mixed_co = Uuid::now_v7();
    let overlong_name = "a".repeat(201);

    let service = CrmTransferServiceImpl::new(
        Arc::new(Workflows::new(contacts)),
        Records {
            domains: HashMap::from([
                ("busy-known.example.com".into(), busy_co),
                ("mixed-known.example.com".into(), mixed_co),
            ]),
            persistent_contended_domains: HashSet::from(["busy-known.example.com".into()]),
            reserved_contacts: HashSet::from(["reserved@mixed-known.example.com".into()]),
            ..Records::default()
        },
        Files::default(),
    );
    let outcome = service
        .import_to_pipeline(
            &viewer(),
            pipeline,
            CsvInput::Text(format!(
                "Contact,Email\n\
                 Busy One,one@busy-known.example.com\n\
                 Busy Two,two@busy-known.example.com\n\
                 Busy Three,three@busy-known.example.com\n\
                 Reserved,reserved@mixed-known.example.com\n\
                 {overlong_name},badname@mixed-known.example.com\n\
                 Valid,ok@mixed-known.example.com\n"
            )),
        )
        .await
        .unwrap();

    assert_eq!((outcome.added, outcome.created_records), (1, 1));
    let attempts = service.records.contact_attempts.lock().unwrap().clone();
    // Contended known-company domain hits the 5s lock wait once across 3 rows.
    assert_eq!(attempts.get("busy-known.example.com").copied(), Some(1));
    // Reserved address and invalid contact name do not consume the contention budget.
    assert_eq!(attempts.get("mixed-known.example.com").copied(), Some(3));
    assert_eq!(
        *service.records.contacts_created.lock().unwrap(),
        [(mixed_co, "ok@mixed-known.example.com".into())]
    );
}
