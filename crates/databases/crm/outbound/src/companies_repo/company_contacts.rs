//! A company's contacts: the whole list, and the Team list a page at a time.

use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::model::{
    CrmCompany, CrmCompanyContactsCursor, CrmCompanyContactsPage, CrmCompanyContactsQuery,
    CrmContact, CrmError,
};

/// Proof that a company is visible to a caller: its team's, not hidden unless
/// the caller may see hidden records, and either Team-visible or owned by
/// `actor`. Only this module builds one, and only from a read that checked
/// those predicates, so [`CompaniesRepositoryImpl::read_company_contacts`]
/// can't run unchecked.
pub(super) struct VisibleCompany {
    id: Uuid,
    include_hidden: bool,
    actor: Option<String>,
}

impl VisibleCompany {
    /// The proof for a company row already verified for `team_id` and `actor`,
    /// or `None` when the row is another team's or hidden from a caller without
    /// `include_hidden`.
    pub(super) fn from_read(
        company: &CrmCompany,
        team_id: &Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Option<Self> {
        (company.team_id == *team_id && (include_hidden || !company.hidden)).then(|| Self {
            id: company.id,
            include_hidden,
            actor: actor.map(str::to_owned),
        })
    }
}

impl CompaniesRepositoryImpl {
    /// The proof for `company_id` when it is `team_id`'s and visible to the
    /// caller; `None` otherwise.
    pub(super) async fn visible_company(
        &self,
        team_id: &Uuid,
        company_id: &Uuid,
        include_hidden: bool,
        actor: Option<&str>,
    ) -> Result<Option<VisibleCompany>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let visible = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM (
                    SELECT id, team_id, hidden, visibility, user_id
                    FROM crm_companies
                    WHERE id = $1
                    OFFSET 0
                ) c
                WHERE c.team_id = $2
                  AND ($3 OR c.hidden = FALSE)
                  AND (c.visibility = 'team' OR c.user_id = $4)
            ) AS "exists!"
            "#,
            company_id,
            team_id,
            include_hidden,
            actor,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        Ok(visible.then(|| VisibleCompany {
            id: *company_id,
            include_hidden,
            actor: actor.map(str::to_owned),
        }))
    }

    /// Every contact of the company visible to the proof's `actor`,
    /// alphabetically by lowercased name (the email when unnamed), ties on
    /// `id DESC`. Hidden contacts only when the proof allows hidden records.
    pub(super) async fn read_company_contacts(
        &self,
        company: &VisibleCompany,
    ) -> Result<Vec<CrmContact>, CrmError> {
        let VisibleCompany {
            id: company_id,
            include_hidden,
            actor,
        } = company;
        sqlx::query_as!(
            CrmContact,
            r#"
            SELECT
                id,
                company_id,
                email,
                name,
                linkedin_url,
                role,
                hidden,
                first_interaction,
                last_interaction,
                created_at,
                updated_at,
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                    ORDER BY ce.email <> LOWER(BTRIM(ct.email)), ce.created_at, ce.email
                ) AS "emails!",
                ARRAY(SELECT p.phone FROM crm_contact_phones p WHERE p.contact_id = ct.id ORDER BY p.created_at, p.phone) AS "phones!",
                ARRAY(
                    SELECT ce.email FROM crm_contact_emails ce
                    WHERE ce.contact_id = ct.id
                      AND EXISTS (
                          SELECT 1 FROM crm_domains d
                          WHERE d.team_id = ct.team_id
                            AND LOWER(d.domain) = split_part(ce.email, '@', 2)
                            AND d.company_id = ct.company_id
                      )
                    ORDER BY ce.created_at, ce.email
                ) AS "company_domain_emails!"
            FROM crm_contacts ct
            WHERE company_id = $1
              AND ($2 OR hidden = FALSE)
              AND (ct.visibility = 'team' OR ct.user_id = $3)
            ORDER BY LOWER(COALESCE(name, email)) ASC, id DESC
            "#,
            company_id,
            include_hidden,
            actor.as_deref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))
    }

    /// One page of the Team list; see
    /// [`crm_core::companies_repo::CompaniesRepository::list_company_contacts_page_for_viewer`].
    pub(super) async fn query_company_contacts_page(
        &self,
        team_id: &Uuid,
        company_id: &Uuid,
        include_hidden: bool,
        actor: Option<&str>,
        query: &CrmCompanyContactsQuery,
    ) -> Result<CrmCompanyContactsPage, CrmError> {
        let (after_name, after_id) = match &query.cursor {
            Some(cursor) => (cursor.sort_name.as_deref(), Some(cursor.id)),
            None => (None, None),
        };

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // One row more than the page holds tells whether another page follows.
        let rows = sqlx::query_file!(
            "src/companies_repo/company_contacts/page.sql",
            company_id,
            team_id,
            include_hidden,
            query.archived,
            query.search,
            after_name,
            after_id,
            query.limit + 1,
            actor,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;

        // No row: the company is not visible to this caller.
        if rows.is_empty() {
            return Err(CrmError::CompanyNotFoundForTeam);
        }

        let mut contacts = Vec::with_capacity(rows.len());
        let mut sort_names = Vec::with_capacity(rows.len());
        for row in rows {
            // The company's row with no contact joined: an empty page.
            let (
                Some(id),
                Some(hidden),
                Some(first_interaction),
                Some(last_interaction),
                Some(created_at),
                Some(updated_at),
            ) = (
                row.id,
                row.hidden,
                row.first_interaction,
                row.last_interaction,
                row.created_at,
                row.updated_at,
            )
            else {
                continue;
            };
            sort_names.push(row.sort_name);
            contacts.push(CrmContact {
                id,
                company_id: row.company_id,
                email: row.email,
                name: row.name,
                linkedin_url: row.linkedin_url,
                role: row.role,
                phones: row.phones,
                hidden,
                first_interaction,
                last_interaction,
                created_at,
                updated_at,
                emails: row.emails,
                company_domain_emails: row.company_domain_emails,
            });
        }

        let page_size = usize::try_from(query.limit).unwrap_or(0);
        if contacts.len() <= page_size {
            return Ok(CrmCompanyContactsPage {
                contacts,
                next_cursor: None,
            });
        }

        contacts.truncate(page_size);
        let next_cursor = contacts.last().map(|last| {
            CrmCompanyContactsCursor::after(
                *company_id,
                query,
                sort_names.swap_remove(page_size - 1),
                last.id,
            )
        });
        Ok(CrmCompanyContactsPage {
            contacts,
            next_cursor,
        })
    }
}
