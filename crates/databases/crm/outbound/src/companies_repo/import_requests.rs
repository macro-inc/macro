//! Import request receipts for companies and contacts (see
//! [`crate::import_requests`]).

use super::*;
use crate::import_requests::{
    complete_contact, lock_member_roles, mark, read, read_for_update, reserve,
};

impl CompaniesRepositoryImpl {
    /// Check `import`'s member (including archive privilege when
    /// `archive_denial` is `Some`) and stamp its receipt in the transaction
    /// that makes its record, just before that commits.
    pub(super) async fn mark_import(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        import: Option<ImportMark>,
        archive_denial: Option<CrmError>,
    ) -> Result<(), CrmError> {
        let Some(import) = import else {
            return Ok(());
        };
        // After the write's record and domain locks, just before it commits:
        // the member must still be in the request's team with CRM access, and
        // stays so until the commit. Only this lock and the stamp after it
        // are bounded by the five-second lock_timeout set here.
        if let Some(member) = &import.member {
            self.lock_import_member(tx, member, &import.request, archive_denial)
                .await?;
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
    /// share-locked until `tx` ends so a removal, role demotion, or CRM-access
    /// change waits for it. A member change holding the row past the
    /// five-second lock_timeout set here returns Contended for a retry,
    /// instead of queueing the domain behind it; the timeout also bounds the
    /// statements after it.
    pub(super) async fn lock_import_member(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        member: &str,
        request: &ImportRequest,
        archive_denial: Option<CrmError>,
    ) -> Result<(), CrmError> {
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut **tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        #[cfg(test)]
        if let Some(notify) = &self.before_member_lock {
            notify.notify_one();
        }
        let teams = lock_member_roles(&mut **tx, member)
            .await
            .map_err(|e| import_lock_contended(CrmError::StorageLayerError(e.into())))?;
        let first = teams.first();
        crm_core::auth::import_membership(
            first.map(|m| (m.team_id, m.crm_allowed)),
            request.team_id,
        )?;
        if let Some(denial) = archive_denial
            && first.is_none_or(|m| !m.archive_allowed)
        {
            return Err(denial);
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
        // With the team held, a missing receipt was never reserved.
        let receipt = read_for_update(&mut *tx, request)
            .await
            .map_err(|e| import_lock_contended(storage(e)))?
            .filter(|receipt| receipt.kind == ImportRecordKind::Contact && receipt.made)
            .ok_or_else(|| {
                CrmError::InvalidRequest("This import request has no contact to finish.".into())
            })?;
        if let Some(member) = member {
            self.lock_import_member(&mut tx, member, request, None)
                .await?;
        }
        if complete_contact(&mut *tx, request, receipt.record_id)
            .await
            .map_err(|e| import_lock_contended(storage(e)))?
        {
            tx.commit().await.map_err(storage)?;
            return Ok(());
        }
        // Already finished: a no-op.
        Ok(())
    }

    /// The company or contact `record_id` of `team_id` is now: itself while it
    /// is live, else the survivor it was merged into; `None` once deleted or
    /// private to another member.
    pub(super) async fn record_now(
        &self,
        team_id: &Uuid,
        kind: ImportRecordKind,
        record_id: &Uuid,
        actor: Option<&str>,
    ) -> Result<Option<Uuid>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let now = match kind {
            ImportRecordKind::Company => {
                sqlx::query_scalar!(
                    r#"
                SELECT COALESCE(
                    (SELECT c.id FROM (
                         SELECT id, team_id, visibility, user_id
                         FROM crm_companies WHERE id = $1 OFFSET 0
                     ) c
                     WHERE c.team_id = $2
                       AND (c.visibility = 'team' OR c.user_id = $3)),
                    (SELECT alias.company_id FROM crm_company_aliases AS alias
                     JOIN crm_companies AS survivor ON survivor.id = alias.company_id
                     WHERE alias.retired_id = $1 AND survivor.team_id = $2
                       AND (survivor.visibility = 'team' OR survivor.user_id = $3))
                ) AS "id""#,
                    record_id,
                    team_id,
                    actor,
                )
                .fetch_one(&mut *tx)
                .await
            }
            ImportRecordKind::Contact => {
                sqlx::query_scalar!(
                    r#"
                SELECT COALESCE(
                    (SELECT ct.id FROM (
                         SELECT id, team_id, company_id, visibility, user_id
                         FROM crm_contacts WHERE id = $1 OFFSET 0
                     ) ct
                     LEFT JOIN crm_companies co ON co.id = ct.company_id
                     WHERE ct.team_id = $2
                       AND (ct.visibility = 'team' OR ct.user_id = $3)
                       AND (ct.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $3)))),
                    (SELECT alias.contact_id FROM crm_contact_aliases AS alias
                     JOIN crm_contacts AS survivor ON survivor.id = alias.contact_id
                     LEFT JOIN crm_companies AS co ON co.id = survivor.company_id
                     WHERE alias.retired_id = $1 AND survivor.team_id = $2
                       AND (survivor.visibility = 'team' OR survivor.user_id = $3)
                       AND (survivor.company_id IS NULL OR (co.team_id = $2 AND (co.visibility = 'team' OR co.user_id = $3))))
                ) AS "id""#,
                    record_id,
                    team_id,
                    actor,
                )
                .fetch_one(&mut *tx)
                .await
            }
            ImportRecordKind::Pipeline | ImportRecordKind::DealEntry => {
                return Err(CrmError::InvalidRequest(
                    "Pipelines and their entries are resolved by the pipeline service.".into(),
                ));
            }
        }
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(now)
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
