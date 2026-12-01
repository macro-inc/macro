//! Import request receipts for companies and contacts (see
//! [`crate::outbound::import_requests`]).

use super::*;
use crate::outbound::import_requests::{mark, read, reserve};

impl CompaniesRepositoryImpl {
    /// Stamp `import`'s receipt in the transaction that makes its record.
    pub(super) async fn mark_import(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        import: Option<ImportMark>,
    ) -> Result<(), CrmError> {
        let Some(import) = import else {
            return Ok(());
        };
        let marked = mark(&mut **tx, &import)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if !marked {
            return Err(CrmError::StorageLayerError(anyhow::anyhow!(
                "the import request was not reserved"
            )));
        }
        Ok(())
    }

    pub(super) async fn reserve_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<ImportReceipt, CrmError> {
        let receipt = reserve(&self.pool, request, kind)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if receipt.kind != kind {
            return Err(CrmError::InvalidRequest(
                "This import request already made another kind of record.".into(),
            ));
        }
        Ok(receipt)
    }

    pub(super) async fn read_request(
        &self,
        request: &ImportRequest,
        kind: ImportRecordKind,
    ) -> Result<Option<ImportReceipt>, CrmError> {
        let receipt = read(&self.pool, request)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        match receipt {
            Some(receipt) if receipt.kind != kind => Err(CrmError::InvalidRequest(
                "This import request already made another kind of record.".into(),
            )),
            receipt => Ok(receipt),
        }
    }

    pub(super) async fn complete_request(&self, request: &ImportRequest) -> Result<(), CrmError> {
        Self::mark_import_on(&self.pool, request).await
    }

    async fn mark_import_on(pool: &PgPool, request: &ImportRequest) -> Result<(), CrmError> {
        mark(
            pool,
            &ImportMark {
                request: *request,
                completed: true,
            },
        )
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(())
    }

    /// The company or contact `record_id` of `team_id` is now: itself while it
    /// is live, else the survivor it was merged into; `None` once deleted.
    pub(super) async fn record_now(
        &self,
        team_id: &Uuid,
        kind: ImportRecordKind,
        record_id: &Uuid,
    ) -> Result<Option<Uuid>, CrmError> {
        let now = match kind {
            ImportRecordKind::Company => {
                sqlx::query_scalar!(
                    r#"
                SELECT COALESCE(
                    (SELECT id FROM crm_companies WHERE id = $1 AND team_id = $2),
                    (SELECT alias.company_id FROM crm_company_aliases AS alias
                     JOIN crm_companies AS survivor ON survivor.id = alias.company_id
                     WHERE alias.retired_id = $1 AND survivor.team_id = $2)
                ) AS "id""#,
                    record_id,
                    team_id,
                )
                .fetch_one(&self.pool)
                .await
            }
            ImportRecordKind::Contact => {
                sqlx::query_scalar!(
                    r#"
                SELECT COALESCE(
                    (SELECT id FROM crm_contacts WHERE id = $1 AND team_id = $2),
                    (SELECT alias.contact_id FROM crm_contact_aliases AS alias
                     JOIN crm_contacts AS survivor ON survivor.id = alias.contact_id
                     WHERE alias.retired_id = $1 AND survivor.team_id = $2)
                ) AS "id""#,
                    record_id,
                    team_id,
                )
                .fetch_one(&self.pool)
                .await
            }
            ImportRecordKind::Pipeline | ImportRecordKind::DealEntry => {
                return Err(CrmError::InvalidRequest(
                    "Pipelines and their entries are resolved by the pipeline service.".into(),
                ));
            }
        };
        now.map_err(|e| CrmError::StorageLayerError(e.into()))
    }
}
