//! Import request receipts for companies and contacts (see
//! [`crate::outbound::import_requests`]).

use super::*;
use crate::outbound::import_requests::{
    complete_contact, lock_member, mark, read, read_for_update, reserve,
};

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
            Self::lock_import_member(tx, member, &import.request).await?;
        }
        // Under the member check's lock_timeout too: a receipt held past it
        // by another write of the request is Contended.
        let marked = mark(&mut **tx, &import)
            .await
            .map_err(|e| import_lock_contended(CrmError::StorageLayerError(e.into())))?;
        if !marked {
            return Err(CrmError::ImportRequestAlreadyMade);
        }
        Ok(())
    }

    /// Classify the import's member from one read of their membership,
    /// share-locked until `tx` ends so a removal or CRM-access change waits
    /// for it. A member change holding the row past the five-second
    /// lock_timeout set here returns Contended for a retry, instead of
    /// queueing the domain behind it; the timeout also bounds the statements
    /// after it.
    async fn lock_import_member(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        member: &str,
        request: &ImportRequest,
    ) -> Result<(), CrmError> {
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut **tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let teams = lock_member(&mut **tx, member)
            .await
            .map_err(|e| import_lock_contended(CrmError::StorageLayerError(e.into())))?;
        crate::domain::auth::import_membership(teams.first().copied(), request.team_id)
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
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .ok_or(CrmError::ImportTeamChanged)?;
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
        member: Option<&str>,
    ) -> Result<(), CrmError> {
        let storage = |e: sqlx::Error| CrmError::StorageLayerError(e.into());
        let mut tx = self.pool.begin().await.map_err(storage)?;
        // Every wait of the completion is bounded: a write of the same
        // request holding the receipt past it returns Contended for a retry.
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        // The team row first, as company and contact creates take it: a team
        // deletion locks it before cascading into members and receipts, so it
        // either waits for this completion or finishes first and leaves no
        // team, never a lock cycle.
        if !Self::team_exists(&mut tx, &request.team_id)
            .await
            .map_err(import_lock_contended)?
        {
            return Err(CrmError::ImportTeamChanged);
        }
        // Then the receipt, then the member: a membership change while this
        // waits on the receipt is seen by the member check, which holds the
        // membership until the commit.
        let receipt = read_for_update(&mut *tx, request)
            .await
            .map_err(|e| import_lock_contended(storage(e)))?;
        if let Some(member) = member {
            Self::lock_import_member(&mut tx, member, request).await?;
        }
        if complete_contact(&mut *tx, request, *record_id)
            .await
            .map_err(|e| import_lock_contended(storage(e)))?
        {
            tx.commit().await.map_err(storage)?;
            return Ok(());
        }
        match receipt {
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

/// A lock wait past the transaction's lock_timeout (55P03), or a deadlock
/// victim (40P01, a safety net behind the lock order), on an import's own
/// statements is Contended: the import retries instead of failing.
fn import_lock_contended(error: CrmError) -> CrmError {
    match &error {
        CrmError::StorageLayerError(source)
            if source
                .downcast_ref::<sqlx::Error>()
                .and_then(sqlx::Error::as_database_error)
                .and_then(|e| e.code())
                .is_some_and(|code| code == "55P03" || code == "40P01") =>
        {
            CrmError::Contended
        }
        _ => error,
    }
}
