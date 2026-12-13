//! Making a company or person private, or Team again.

use super::{
    CompaniesRepositoryImpl, contact_update::lock_wait_as_contended, lock_timeout_as_contended,
};
use crate::record_visibility::advance_team_visibility_revision;
use crm_core::{
    model::CrmError,
    record_visibility::{
        RecordVisibility, RecordVisibilityFacts, RecordVisibilityRepository, VisibilityChange,
        VisibilitySet,
    },
};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

fn db(error: sqlx::Error) -> CrmError {
    CrmError::StorageLayerError(error.into())
}

fn stored(change: VisibilityChange, actor: &str) -> (&'static str, Option<&str>) {
    match change {
        VisibilityChange::TeamToPrivate => ("private", Some(actor)),
        VisibilityChange::PrivateToTeam => ("team", None),
    }
}

impl CompaniesRepositoryImpl {
    /// A visibility change introduces or removes private records, so it takes
    /// both team privacy locks exclusively, before the team and any row.
    async fn begin_visibility_change(
        pool: &PgPool,
        team: Uuid,
    ) -> Result<Transaction<'static, Postgres>, CrmError> {
        let mut tx = pool.begin().await.map_err(db)?;
        Self::set_default_statement_timeout(&mut tx).await?;
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Self::lock_email_privacy(&mut tx, team, true)
            .await
            .map_err(lock_wait_as_contended)?;
        Self::lock_private_records(&mut tx, team, true)
            .await
            .map_err(lock_wait_as_contended)?;
        if !Self::team_exists(&mut tx, &team)
            .await
            .map_err(lock_wait_as_contended)?
        {
            return Err(CrmError::CrmDisabledForTeam);
        }
        Ok(tx)
    }

    /// The team privacy locks a manual create takes before the team and any
    /// row: shared, or both exclusively, as a visibility change takes them,
    /// for a record its creator keeps to themselves.
    pub(super) async fn lock_for_manual_create(
        tx: &mut Transaction<'_, Postgres>,
        team: Uuid,
        private: bool,
    ) -> Result<(), CrmError> {
        if private {
            Self::lock_email_privacy(tx, team, true).await?;
        }
        Self::lock_private_records(tx, team, private).await
    }

    /// Store a company just inserted in `tx` as kept to `actor`, by the
    /// policy that makes a Team company private. It was never visible to
    /// teammates, so no cache of theirs has it to drop.
    pub(super) async fn keep_new_company_private(
        tx: &mut Transaction<'_, Postgres>,
        team: Uuid,
        company: Uuid,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let actor = actor.ok_or(CrmError::PrivateRecordsUnavailable)?;
        // The creator sees what they just added unless their CRM access is gone.
        let facts = Self::company_visibility_facts(tx, team, company, actor)
            .await?
            .ok_or(CrmError::AccessDenied)?;
        if !facts.private_at_creation()? {
            return Ok(());
        }
        sqlx::query!(
            "UPDATE crm_companies SET visibility = 'private', user_id = $3 WHERE id = $1 AND team_id = $2",
            company,
            team,
            actor,
        )
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        Self::record_company_matching_change(tx, team, company).await
    }

    /// [`Self::keep_new_company_private`] for a person; one at a private
    /// company is private through it and stays as inserted.
    pub(super) async fn keep_new_contact_private(
        tx: &mut Transaction<'_, Postgres>,
        team: Uuid,
        contact: Uuid,
        actor: Option<&str>,
    ) -> Result<(), CrmError> {
        let actor = actor.ok_or(CrmError::PrivateRecordsUnavailable)?;
        let facts = Self::contact_visibility_facts(tx, team, contact, actor)
            .await?
            .ok_or(CrmError::AccessDenied)?;
        if !facts.private_at_creation()? {
            return Ok(());
        }
        sqlx::query!(
            "UPDATE crm_contacts SET visibility = 'private', user_id = $3 WHERE id = $1 AND team_id = $2",
            contact,
            team,
            actor,
        )
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        Self::record_contact_matching_change(tx, team, contact).await
    }

    async fn company_visibility_facts(
        tx: &mut Transaction<'_, Postgres>,
        team: Uuid,
        company: Uuid,
        actor: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        sqlx::query_file_as!(
            RecordVisibilityFacts,
            "src/record_visibility/company.sql",
            company,
            actor,
            team
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)
    }

    async fn contact_visibility_facts(
        tx: &mut Transaction<'_, Postgres>,
        team: Uuid,
        contact: Uuid,
        actor: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        sqlx::query_file_as!(
            RecordVisibilityFacts,
            "src/record_visibility/contact.sql",
            contact,
            actor,
            team
        )
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)
    }

    /// The transaction behind [`RecordVisibilityRepository::set_company_visibility`].
    async fn change_company_visibility(
        pool: &PgPool,
        team: Uuid,
        company: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> Result<Option<VisibilitySet>, CrmError> {
        async {
            let mut tx = Self::begin_visibility_change(pool, team).await?;
            let Some(hidden) = sqlx::query_scalar!(
                "SELECT hidden FROM crm_companies WHERE id = $1 AND team_id = $2 FOR UPDATE",
                company,
                team,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| lock_wait_as_contended(db(e)))?
            else {
                return Ok(None);
            };
            let Some(facts) = Self::company_visibility_facts(&mut tx, team, company, actor).await?
            else {
                return Ok(None);
            };
            let Some(change) = facts.change_to(to)? else {
                tx.commit().await.map_err(db)?;
                return Ok(Some(VisibilitySet {
                    facts,
                    changed: false,
                }));
            };
            let (visibility, owner) = stored(change, actor);
            sqlx::query!(
                "UPDATE crm_companies SET visibility = $3, user_id = $4 WHERE id = $1 AND team_id = $2",
                company,
                team,
                visibility,
                owner,
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if change == VisibilityChange::TeamToPrivate {
                advance_team_visibility_revision(&mut tx, team, Some(actor)).await?;
            }
            // A person in the Trash keeps their company's visibility, which
            // decides how they come back once that company is gone, and who
            // alone sees them there.
            sqlx::query!(
                r#"UPDATE crm_removed_records r
                   SET snapshot = jsonb_set(r.snapshot, '{parent_visibility}', to_jsonb($3::text)),
                       user_id = CASE WHEN r.snapshot->'contact'->>'visibility' = 'private' THEN r.user_id
                                    ELSE $4 END
                   FROM crm_record_removals m
                   WHERE m.team_id = $1 AND r.removal_id = m.id AND r.record_type = 'contact'
                     AND (r.snapshot->'contact'->>'company_id')::uuid IN (
                         SELECT $2::uuid
                         UNION ALL
                         SELECT a.retired_id FROM crm_company_aliases a WHERE a.company_id = $2
                     )
                     AND r.snapshot->>'parent_visibility' IS DISTINCT FROM $3"#,
                team,
                company,
                visibility,
                owner,
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            Self::record_company_matching_change(&mut tx, team, company).await?;
            Self::record_company_contacts_matching_change(&mut tx, team, company, true, hidden)
                .await?;
            let after = Self::company_visibility_facts(&mut tx, team, company, actor).await?;
            tx.commit().await.map_err(db)?;
            Ok(after.map(|facts| VisibilitySet {
                facts,
                changed: true,
            }))
        }
        .await
        .map_err(lock_timeout_as_contended)
    }

    /// The transaction behind [`RecordVisibilityRepository::set_contact_visibility`].
    async fn change_contact_visibility(
        pool: &PgPool,
        team: Uuid,
        contact: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> Result<Option<VisibilitySet>, CrmError> {
        async {
            let mut tx = Self::begin_visibility_change(pool, team).await?;
            if sqlx::query_scalar!(
                "SELECT id FROM crm_contacts WHERE id = $1 AND team_id = $2 FOR UPDATE",
                contact,
                team,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| lock_wait_as_contended(db(e)))?
            .is_none()
            {
                return Ok(None);
            }
            let Some(facts) = Self::contact_visibility_facts(&mut tx, team, contact, actor).await?
            else {
                return Ok(None);
            };
            let Some(change) = facts.change_to(to)? else {
                tx.commit().await.map_err(db)?;
                return Ok(Some(VisibilitySet {
                    facts,
                    changed: false,
                }));
            };
            let (visibility, owner) = stored(change, actor);
            sqlx::query!(
                "UPDATE crm_contacts SET visibility = $3, user_id = $4 WHERE id = $1 AND team_id = $2",
                contact,
                team,
                visibility,
                owner,
            )
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if change == VisibilityChange::TeamToPrivate {
                advance_team_visibility_revision(&mut tx, team, Some(actor)).await?;
            }
            Self::record_contact_matching_change(&mut tx, team, contact).await?;
            let after = Self::contact_visibility_facts(&mut tx, team, contact, actor).await?;
            tx.commit().await.map_err(db)?;
            Ok(after.map(|facts| VisibilitySet {
                facts,
                changed: true,
            }))
        }
        .await
        .map_err(lock_timeout_as_contended)
    }
}

/// Reads and writes on `pool`, the service's primary, never the activity-edges
/// replica: replica lag cannot authorize privacy.
impl RecordVisibilityRepository for CompaniesRepositoryImpl {
    #[tracing::instrument(name = "crm.company_visibility.facts", skip_all, fields(company_id = %company), err)]
    async fn company_visibility(
        &self,
        team: Uuid,
        company: Uuid,
        actor: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let facts = sqlx::query_file_as!(
            RecordVisibilityFacts,
            "src/record_visibility/company.sql",
            company,
            actor,
            team
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(facts)
    }

    #[tracing::instrument(name = "crm.contact_visibility.facts", skip_all, fields(contact_id = %contact), err)]
    async fn contact_visibility(
        &self,
        team: Uuid,
        contact: Uuid,
        actor: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let facts = sqlx::query_file_as!(
            RecordVisibilityFacts,
            "src/record_visibility/contact.sql",
            contact,
            actor,
            team
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(facts)
    }

    #[tracing::instrument(name = "crm.company_visibility.write", skip_all, fields(company_id = %company), err)]
    async fn set_company_visibility(
        &self,
        team: Uuid,
        company: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> Result<Option<VisibilitySet>, CrmError> {
        Self::change_company_visibility(&self.pool, team, company, actor, to).await
    }

    #[tracing::instrument(name = "crm.contact_visibility.write", skip_all, fields(contact_id = %contact), err)]
    async fn set_contact_visibility(
        &self,
        team: Uuid,
        contact: Uuid,
        actor: &str,
        to: RecordVisibility,
    ) -> Result<Option<VisibilitySet>, CrmError> {
        Self::change_contact_visibility(&self.pool, team, contact, actor, to).await
    }

    #[tracing::instrument(
        name = "crm.company_people.page",
        skip_all,
        fields(company_id = %company, continued = after.is_some(), limit, people = tracing::field::Empty),
        err
    )]
    async fn company_people_page(
        &self,
        team: Uuid,
        company: Uuid,
        after: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<Uuid>, CrmError> {
        let people = sqlx::query_file_scalar!(
            "src/record_visibility/company_people.sql",
            company,
            team,
            after,
            limit
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tracing::Span::current().record("people", people.len());
        Ok(people)
    }
}
