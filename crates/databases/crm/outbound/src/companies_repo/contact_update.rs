use super::{CompaniesRepositoryImpl, lock_timeout_as_contended};
use crm_core::{
    companies_repo::NewContactFields,
    contact_phones::PhoneSource,
    contact_update::ContactFieldUpdate,
    model::{CrmContact, CrmError},
    record_visibility::{RecordVisibility, RecordVisibilityFacts},
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

/// Turns a lock wait past `lock_timeout` (`55P03`), a deadlock victim (`40P01`),
/// or a lock wait interrupted by `statement_timeout` (`57014`) into
/// [`CrmError::Contended`], so contact edits queued behind a long
/// `crm-email:{team}` holder return 503 instead of 500.
pub(crate) fn lock_wait_as_contended(error: CrmError) -> CrmError {
    match &error {
        CrmError::StorageLayerError(source)
            if source
                .downcast_ref::<sqlx::Error>()
                .and_then(sqlx::Error::as_database_error)
                .and_then(|e| e.code())
                .is_some_and(|code| matches!(code.as_ref(), "55P03" | "40P01" | "57014")) =>
        {
            CrmError::Contended
        }
        _ => error,
    }
}

impl CompaniesRepositoryImpl {
    #[tracing::instrument(skip_all, fields(%team_id, %contact_id), err)]
    pub(super) async fn update_contact_details(
        &self,
        team_id: &Uuid,
        contact_id: &Uuid,
        update: &ContactFieldUpdate,
        include_hidden: bool,
        actor: Option<&str>,
        may_change_visibility: bool,
    ) -> Result<CrmContact, CrmError> {
        async {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            Self::set_default_statement_timeout(&mut tx).await?;
            sqlx::query!("SET LOCAL lock_timeout = '5s'")
                .execute(&mut *tx)
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            // Reassignment changes the parent used by contribution/read eligibility.
            // Serialize it with privacy changes and population before domain/row locks;
            // taking this lock never enrolls a mailbox or requires consent.
            // Every writer that adds private records takes exclusive `crm-email`
            // first, so a `false` presence probe here holds until commit.
            Self::lock_email_privacy(&mut tx, *team_id, true)
                .await
                .map_err(lock_wait_as_contended)?;
            if Self::team_has_private_records(&mut tx, *team_id).await? {
                Self::lock_private_records(&mut tx, *team_id, true)
                    .await
                    .map_err(lock_wait_as_contended)?;
            }
            // The team row before reading the contact: a team deleted meanwhile
            // is gone here (`CrmDisabledForTeam`), never a missing contact, and a
            // deletion after this waits for the update.
            if !Self::team_exists(&mut tx, team_id)
                .await
                .map_err(lock_wait_as_contended)?
            {
                return Err(CrmError::CrmDisabledForTeam);
            }
            let before = Self::read_contact(&mut *tx, team_id, contact_id, true, true, actor)
                .await?
                .ok_or(CrmError::ContactNotFoundForTeam)?;
            #[cfg(test)]
            if let Some(gate) = &self.after_contact_update_first_read {
                gate.entered.notify_one();
                gate.resume.notified().await;
            }

        let mut company_ids: Vec<Uuid> = before.company_id.into_iter().collect();
        if let ContactFieldUpdate::Company(destination) = update {
            company_ids.push(*destination);
        }
        company_ids.sort_unstable();
        company_ids.dedup();
        let edited_address = match update {
            ContactFieldUpdate::Email(email)
            | ContactFieldUpdate::AddEmail(email)
            | ContactFieldUpdate::RemoveEmail(email) => Some(email),
            ContactFieldUpdate::Company(_) | ContactFieldUpdate::NoCompany => None,
        };

        // Sync teardown takes domain locks before touching companies/contacts.
        // Gather every lock before taking any row lock; never invert that order.
        let mut domains = sqlx::query_scalar!(
            "SELECT LOWER(domain) AS \"domain!\" FROM crm_domains WHERE team_id = $1 AND company_id = ANY($2)",
            team_id,
            &company_ids,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        for address in before.emails.iter().chain(edited_address) {
            if let Some((_, domain)) = address.split_once('@') {
                domains.push(domain.to_ascii_lowercase());
            }
        }
        domains.sort_unstable();
        domains.dedup();
        for domain in domains {
            Self::lock_team_domain(&mut tx, team_id, &domain)
                .await
                .map_err(lock_wait_as_contended)?;
        }
        let companies = sqlx::query!(
            "SELECT id, hidden, visibility, user_id FROM crm_companies WHERE team_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
            team_id,
            &company_ids,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| lock_wait_as_contended(CrmError::StorageLayerError(e.into())))?;

        // The contact row lock also covers its address rows: only this path
        // and the primary-address trigger write them, both under that lock.
        let locked_contact = sqlx::query!(
            "SELECT id, visibility, user_id FROM crm_contacts WHERE id = $1 AND team_id = $2 FOR UPDATE",
            contact_id,
            team_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| lock_wait_as_contended(CrmError::StorageLayerError(e.into())))?
        .ok_or(CrmError::ContactNotFoundForTeam)?;
        if locked_contact.visibility == "private" && locked_contact.user_id.as_deref() != actor {
            return Err(CrmError::ContactNotFoundForTeam);
        }
        let current = Self::read_contact(&mut *tx, team_id, contact_id, true, true, actor)
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        // Re-check the live parent of the locked contact even when the contact
        // moved since `before` and its new parent was not in `companies`
        // (plain SELECT so no company row lock is taken after the contact lock).
        let (parent_hidden, parent_private) = match current.company_id {
            None => (false, false),
            Some(parent_id) => {
                if let Some(company) = companies.iter().find(|company| company.id == parent_id) {
                    if company.visibility == "private" && company.user_id.as_deref() != actor {
                        return Err(CrmError::ContactNotFoundForTeam);
                    }
                    (company.hidden, company.visibility == "private")
                } else {
                    let parent = sqlx::query!(
                        r#"SELECT hidden, visibility, user_id FROM (
                               SELECT hidden, visibility, user_id, team_id
                               FROM crm_companies WHERE id = $1 OFFSET 0
                           ) co WHERE co.team_id = $2"#,
                        parent_id,
                        team_id,
                    )
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| CrmError::StorageLayerError(e.into()))?
                    .ok_or(CrmError::ContactNotFoundForTeam)?;
                    if parent.visibility == "private" && parent.user_id.as_deref() != actor {
                        return Err(CrmError::ContactNotFoundForTeam);
                    }
                    (parent.hidden, parent.visibility == "private")
                }
            }
        };
        if !include_hidden && (current.hidden || parent_hidden) {
            return Err(CrmError::ContactNotFoundForTeam);
        }
        // The locks above were chosen from the first read. A contact that
        // moved or changed addresses since may need others, so only an edit
        // it already satisfies is answered.
        let moved = current.company_id != before.company_id || current.emails != before.emails;
        let change = update.resolve(&current)?;
        if change.changes_nothing(&current) {
            tx.commit()
                .await
                .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            return Ok(current);
        }
        if moved {
            return Err(CrmError::InvalidRequest(
                "contact changed; reload and try again".into(),
            ));
        }

        let mut destination_private = false;
        if change.company_id != current.company_id {
            if parent_hidden && !current.hidden {
                return Err(CrmError::CompanyHidden);
            }
            if let Some(destination) = change.company_id {
                let company = companies
                    .iter()
                    .find(|company| {
                        company.id == destination
                            && (company.visibility == "team" || company.user_id.as_deref() == actor)
                    })
                    .ok_or(CrmError::CompanyNotFoundForTeam)?;
                if company.hidden {
                    return Err(CrmError::CompanyHidden);
                }
                destination_private = company.visibility == "private";
            }
        }
        // Out from under a private company a Team person is the team's again,
        // so the move needs what sharing them directly needs.
        if change.company_id != current.company_id
            && locked_contact.visibility == "team"
            && parent_private
            && !destination_private
            && !may_change_visibility
        {
            return Err(CrmError::PrivateRecordsUnavailable);
        }
        // Under a private company a Team person becomes private, so the move
        // needs what making them private directly needs.
        if locked_contact.visibility == "team" && !parent_private && destination_private {
            let actor = actor
                .filter(|_| may_change_visibility)
                .ok_or(CrmError::PrivateRecordsUnavailable)?;
            sqlx::query_file_as!(
                RecordVisibilityFacts,
                "src/record_visibility/contact.sql",
                contact_id,
                actor,
                team_id
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?
            .ok_or(CrmError::ContactNotFoundForTeam)?
            .change_to(RecordVisibility::Private)?;
        }

        if let Some(added) = &change.added
            && let Some((_, domain)) = added.split_once('@')
        {
            Self::refuse_private_company_domain(
                &mut tx,
                team_id,
                &domain.to_ascii_lowercase(),
                actor,
            )
            .await?;
        }

        // A new address must be free across the team; a contact that moves
        // must not share any of its addresses. Every email writer takes its
        // domain lock before rows. Check private-contact reservations first so
        // non-owners always receive a uniform 409 conflict regardless of
        // whether another member's private holder is archived.
        let must_be_free: Vec<String> = if change.company_id != current.company_id {
            current
                .emails
                .iter()
                .cloned()
                .chain(change.added.clone())
                .collect()
        } else {
            change.added.iter().cloned().collect()
        };
        if !must_be_free.is_empty() {
            for address in &must_be_free {
                Self::refuse_private_contact_email(&mut tx, team_id, address, actor).await?;
            }
            let duplicates = sqlx::query!(
                r#"SELECT COUNT(*) AS "count!",
                          COALESCE(BOOL_OR(ct.hidden OR COALESCE(co.hidden, FALSE)), FALSE) AS "hidden!"
                   FROM crm_contact_emails ce
                   JOIN crm_contacts ct ON ct.id = ce.contact_id
                   LEFT JOIN crm_companies co ON co.id = ct.company_id
                   WHERE ce.email = ANY($2) AND ct.team_id = $1 AND ct.id <> $3"#,
                team_id,
                &must_be_free,
                contact_id,
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
            if duplicates.count > 0 {
                if !include_hidden && duplicates.hidden {
                    return Err(CrmError::InvalidRequest(
                        "contact change unavailable".into(),
                    ));
                }
                return Err(CrmError::ContactAlreadyExistsForTeam);
            }
        }

        if let Some(added) = &change.added {
            sqlx::query!(
                "INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, $2) ON CONFLICT (contact_id, email) DO NOTHING",
                contact_id,
                added,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }
        sqlx::query!(
            "UPDATE crm_contacts SET email = $3, company_id = $4, manually_created = TRUE WHERE id = $1 AND team_id = $2",
            contact_id,
            team_id,
            change.primary,
            change.company_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|error| error.is_unique_violation())
            {
                CrmError::ContactAlreadyExistsForTeam
            } else {
                CrmError::StorageLayerError(error.into())
            }
        })?;
        // Nothing else is deleted: the contact stops matching this address,
        // so its mail no longer shows on the contact and sync no longer
        // routes it here.
        if let Some(removed) = &change.removed {
            sqlx::query!(
                "DELETE FROM crm_contact_emails WHERE contact_id = $1 AND email = $2",
                contact_id,
                removed,
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }

        // Choosing a different primary among held addresses changes display,
        // not the live address set matched by a rule.
        if change.added.is_some()
            || change.removed.is_some()
            || change.company_id != current.company_id
        {
            Self::record_contact_matching_change(&mut tx, *team_id, *contact_id).await?;
        }
        if locked_contact.visibility == "team" && !parent_private && destination_private {
            crate::record_visibility::advance_team_visibility_revision(&mut tx, *team_id, actor)
                .await?;
        }
        let contact = Self::read_contact(&mut *tx, team_id, contact_id, true, true, actor)
            .await?
            .ok_or(CrmError::ContactNotFoundForTeam)?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(contact)
        }
        .await
        .map_err(lock_timeout_as_contended)
    }

    /// A person's role, LinkedIn profile and numbers, written with the person
    /// in the transaction that inserted them. No merge can reach a person
    /// before they commit, so the numbers skip the privacy lock a number edit
    /// takes.
    pub(super) async fn store_new_contact_fields(
        tx: &mut Transaction<'_, Postgres>,
        contact: Uuid,
        fields: &NewContactFields,
    ) -> Result<(), CrmError> {
        if fields.role.is_some() || fields.linkedin_url.is_some() {
            sqlx::query!(
                "UPDATE crm_contacts SET role = $2, linkedin_url = $3 WHERE id = $1",
                contact,
                fields.role.as_deref(),
                fields.linkedin_url.as_deref(),
            )
            .execute(&mut **tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }
        if !fields.phones.is_empty() {
            let numbers: Vec<String> = fields.phones.iter().map(ToString::to_string).collect();
            sqlx::query!(
                r#"
                INSERT INTO crm_contact_phones (contact_id, phone, source, created_at)
                SELECT $1, item.phone, $3, now() + item.ord * INTERVAL '1 microsecond'
                FROM UNNEST($2::text[]) WITH ORDINALITY AS item(phone, ord)
                ON CONFLICT (contact_id, phone) DO NOTHING
                "#,
                contact,
                &numbers,
                PhoneSource::Manual.as_ref(),
            )
            .execute(&mut **tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        }
        Ok(())
    }
}
