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
    // drop it and whoever gains it to read it.
    async fn set_company_visibility(
        &self,
        access: &CrmCompanyReceipt<EditAccessLevel>,
        to: RecordVisibility,
    ) -> Result<RecordVisibilityView, CrmError> {
        let company = access.company_id()?;
        let (view, changed) = self
            .record_visibility()
            .set_company(access, to, async {
                let records = self
                    .company_and_its_people(&access.team_id(), company, access.member_user())
                    .await;
                let viewers_before = self
                    .viewers_before(&records, to == RecordVisibility::Private)
                    .await;
                (records, viewers_before)
            })
            .await?;
        if let Some((records, viewers_before)) = changed {
            self.visibility_changed(records, viewers_before);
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
