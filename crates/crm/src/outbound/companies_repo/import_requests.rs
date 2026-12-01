//! Import request receipts for companies and contacts (see
//! [`crate::outbound::import_requests`]).

use super::*;
use crate::outbound::import_requests::{complete_contact, lock_member, mark, read, reserve};

impl CompaniesRepositoryImpl {
    /// Check `import`'s member and stamp its receipt in the transaction that
    /// makes its record, just before that commits.
    pub(super) async fn mark_import(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        import: Option<ImportMark>,
    ) -> Result<(), CrmError> {
        let Some(import) = import else {
            return Ok(());
        };
        // After the write's record and domain locks, just before it commits:
        // the member must still be in the request's team with CRM access, and
        // stays so until the commit. Only this lock and the stamp after it
        // are bounded by the five-second lock_timeout set here.
        if let Some(member) = &import.member {
            // A member change holding the row past this returns Contended
            // for a retry, instead of queueing the domain behind it.
            sqlx::query!("SET LOCAL lock_timeout = '5s'")
                .execute(&mut **tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            let teams = lock_member(&mut **tx, member)
                .await
                .map_err(|e| lock_timeout_as_contended(CrmError::StorageLayerError(e.into())))?;
            match teams
                .iter()
                .find(|(team_id, _)| *team_id == import.request.team_id)
            {
                Some((_, true)) => {}
                Some((_, false)) => return Err(CrmError::AccessDenied),
                None => return Err(CrmError::ImportTeamChanged),
            }
        }
        // Under the member check's lock_timeout too: a receipt held past it
        // by another write of the request is Contended.
        let marked = mark(&mut **tx, &import)
            .await
            .map_err(|e| lock_timeout_as_contended(CrmError::StorageLayerError(e.into())))?;
        if !marked {
            return Err(CrmError::ImportRequestAlreadyMade);
        }
        Ok(())
    }

    /// Under the record's id lock, before any check a create could refuse
    /// on: another write that made `import`'s record first stamped it under
    /// this lock, so this write stops and the request is read as a replay
    /// instead of being refused, or matched to another record, on what the
    /// first write or the user did since.
    pub(super) async fn refuse_made_import(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        import: Option<&ImportMark>,
    ) -> Result<(), CrmError> {
        let Some(import) = import else {
            return Ok(());
        };
        let receipt = read(&mut **tx, &import.request)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        if receipt.is_some_and(|receipt| receipt.made) {
            return Err(CrmError::ImportRequestAlreadyMade);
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

    /// Finish a made contact's create; finishing one already finished is a
    /// no-op.
    pub(super) async fn complete_request(
        &self,
        request: &ImportRequest,
        record_id: &Uuid,
    ) -> Result<(), CrmError> {
        let storage = |e: sqlx::Error| CrmError::StorageLayerError(e.into());
        if complete_contact(&self.pool, request, *record_id)
            .await
            .map_err(storage)?
        {
            return Ok(());
        }
        match read(&self.pool, request).await.map_err(storage)? {
            Some(receipt)
                if receipt.kind == ImportRecordKind::Contact
                    && receipt.record_id == *record_id
                    && receipt.made
                    && receipt.completed =>
            {
                Ok(())
            }
            _ => Err(CrmError::InvalidRequest(
                "This import request has no unfinished contact to finish.".into(),
            )),
        }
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
