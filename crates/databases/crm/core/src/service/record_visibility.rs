use super::CrmServiceImpl;
use crate::{
    auth::{CrmCompanyReceipt, CrmContactReceipt},
    companies_repo::CompaniesRepository,
    company_metadata_resolver::CompanyMetadataResolver,
    model::CrmError,
    record_changes::ChangedRecord,
    record_visibility::{
        PrivateRecordsGate, RecordVisibility, RecordVisibilityApi, RecordVisibilityRepository,
        RecordVisibilityService, RecordVisibilityView,
    },
};
use entity_access_core::models::{EditAccessLevel, ViewAccessLevel};
use std::sync::Arc;

/// People read per page when a company's visibility change is told.
const PEOPLE_PAGE: i64 = 200;

impl<CR, R> CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository + RecordVisibilityRepository + Clone,
    R: CompanyMetadataResolver,
{
    fn record_visibility(
        &self,
    ) -> RecordVisibilityService<CR, Option<Arc<dyn PrivateRecordsGate>>> {
        RecordVisibilityService::new(
            self.companies_repository.clone(),
            self.private_records_gate.clone(),
        )
    }

    /// The Team people of `company`, whose visibility just changed with it:
    /// every one, a page at a time. When a page fails, those read before it;
    /// none when no one is told.
    async fn people_following(&self, team: uuid::Uuid, company: uuid::Uuid) -> Vec<uuid::Uuid> {
        let mut people = Vec::new();
        if self.record_changes.is_none() {
            return people;
        }
        loop {
            let after = people.last().copied();
            match self
                .companies_repository
                .company_people_page(team, company, after, PEOPLE_PAGE)
                .await
            {
                Ok(page) => {
                    let done = page.len() < PEOPLE_PAGE as usize;
                    people.extend(page);
                    if done {
                        return people;
                    }
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "failed to list a company's people");
                    return people;
                }
            }
        }
    }
}

impl<CR, R> RecordVisibilityApi for CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository + RecordVisibilityRepository + Clone,
    R: CompanyMetadataResolver,
{
    async fn company_visibility(
        &self,
        access: &CrmCompanyReceipt<ViewAccessLevel>,
    ) -> Result<RecordVisibilityView, CrmError> {
        self.record_visibility().company(access).await
    }

    async fn contact_visibility(
        &self,
        access: &CrmContactReceipt<ViewAccessLevel>,
    ) -> Result<RecordVisibilityView, CrmError> {
        self.record_visibility().contact(access).await
    }

    // Like an archive or restore, a change tells whoever loses the record to
    // drop it and whoever gains it to read it. Its people follow the company,
    // so the company's viewers stand for theirs and every one is told.
    async fn set_company_visibility(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> Result<RecordVisibilityView, CrmError> {
        let company = access.company_id()?;
        let (view, changed) = self
            .record_visibility()
            .set_company(access, to, async {
                self.viewers_before(
                    &[ChangedRecord::Company(company)],
                    to == RecordVisibility::Private,
                )
                .await
                .into_iter()
                .flat_map(|viewers| viewers.users)
                .collect::<Vec<_>>()
            })
            .await?;
        if let Some(viewers_before) = changed {
            let people = self.people_following(access.team_id(), company).await;
            self.company_visibility_changed(company, people, viewers_before);
        }
        Ok(view)
    }

    async fn set_contact_visibility(
        &self,
        access: &CrmContactReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> Result<RecordVisibilityView, CrmError> {
        let records = vec![ChangedRecord::Contact(access.contact_id()?)];
        let (view, changed) = self
            .record_visibility()
            .set_contact(access, to, async {
                self.viewers_before(&records, to == RecordVisibility::Private)
                    .await
            })
            .await?;
        if let Some(viewers_before) = changed {
            self.visibility_changed(records, viewers_before);
        }
        Ok(view)
    }
}
