//! Contact filtering and keyset pagination over viewer-authorized team records.

use chrono::{DateTime, Utc};
use filter_ast::Expr;
use item_filters::ast::crm_contact::CrmContactLiteral;
use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

use super::CompaniesRepositoryImpl;
use crm_core::{
    companies_repo::{CrmCompanyListSort, CrmCompanySoupCursor},
    contact_listing::{
        CrmContactForSoup, CrmContactListQuery, CrmContactListScope, CrmContactListing,
        contact_hidden_requested, contact_ids_only,
    },
    model::{CrmContact, CrmError},
};

#[derive(sqlx::FromRow)]
struct ContactRow {
    id: Uuid,
    company_id: Option<Uuid>,
    team_id: Uuid,
    company_name: Option<String>,
    email: Option<String>,
    name: Option<String>,
    linkedin_url: Option<String>,
    role: Option<String>,
    phones: Vec<String>,
    hidden: bool,
    private: bool,
    first_interaction: DateTime<Utc>,
    last_interaction: DateTime<Utc>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    viewed_at: Option<DateTime<Utc>>,
    emails: Vec<String>,
    company_domain_emails: Vec<String>,
}

impl CompaniesRepositoryImpl {
    pub(super) async fn query_contacts_for_soup(
        &self,
        scope: CrmContactListScope<'_>,
        viewer_id: &str,
        query: &CrmContactListQuery,
    ) -> Result<Vec<CrmContactForSoup>, CrmError> {
        // Arbitrary boolean filter trees require dynamic SQL. Every value is
        // bound, and all SQL identifiers/operators come from closed Rust enums.
        let ids_only = contact_ids_only(&query.filter);
        let membership = query.listing == CrmContactListing::SyncMembership;
        let mut sql = QueryBuilder::<Postgres>::new(if membership {
            include_str!("contact_listing/membership_candidates.sql")
        } else {
            include_str!("contact_listing/candidates.sql")
        });
        if membership {
            sql.push_bind(viewer_id.to_owned());
        } else if ids_only {
            // A hydration batch targets a few contact IDs. Keep the directory
            // and history reads as point lookups even with a generic plan.
            sql.push(include_str!("contact_listing/explicit_id_joins.sql"))
                .push_bind(viewer_id.to_owned())
                .push(
                    r#", ct.id::text, 'crm_contact')
                        ORDER BY "userId", "itemId", "itemType" LIMIT 1
                    ) uh ON uh."itemId" = ct.id::text AND uh."itemType" = 'crm_contact'
                       AND uh."userId" = "#,
                )
                .push_bind(viewer_id.to_owned());
        } else {
            sql.push(include_str!("contact_listing/browse_joins.sql"))
                .push_bind(viewer_id.to_owned());
        }
        match scope {
            CrmContactListScope::Viewer(user_id) => {
                sql.push(" JOIN team_user tu ON tu.team_id = ct.team_id AND tu.user_id = ")
                    .push_bind(user_id.to_owned())
                    .push(
                        " WHERE (tu.crm_access OR tu.team_role <> 'member') AND (NOT (ct.hidden OR co.hidden IS TRUE) OR tu.team_role <> 'member') AND (ct.visibility = 'team' OR ct.user_id = ",
                    )
                    .push_bind(user_id.to_owned())
                    .push(
                        ") AND (ct.company_id IS NULL OR (co.team_id = ct.team_id AND (co.visibility = 'team' OR co.user_id = ",
                    )
                    .push_bind(user_id.to_owned())
                    .push(")))");
            }
            CrmContactListScope::Team {
                team_id,
                include_hidden,
            } => {
                sql.push(" WHERE ct.team_id = ")
                    .push_bind(team_id)
                    .push(
                        " AND ct.visibility = 'team' AND (ct.company_id IS NULL OR (co.team_id = ct.team_id AND co.visibility = 'team'))",
                    );
                if !include_hidden {
                    sql.push(" AND NOT (ct.hidden OR co.hidden IS TRUE)");
                }
            }
        }
        if !ids_only && !contact_hidden_requested(&query.filter) {
            sql.push(" AND NOT (ct.hidden OR co.hidden IS TRUE)");
        }
        sql.push(" AND ");
        push_filter(&mut sql, &query.filter);
        sql.push(if membership {
            include_str!("contact_listing/membership_page.sql")
        } else {
            include_str!("contact_listing/page.sql")
        });
        sql.push(if ids_only { "TRUE" } else { "email_rank = 1" });
        let sort = match query.sort {
            CrmCompanyListSort::CreatedAt => "first_interaction",
            CrmCompanyListSort::UpdatedAt => "last_interaction",
            CrmCompanyListSort::ViewedAt => "COALESCE(viewed_at, '1970-01-01'::timestamptz)",
            CrmCompanyListSort::ViewedUpdated => "COALESCE(viewed_at, last_interaction)",
            CrmCompanyListSort::Name { ascending } => {
                push_name_page(&mut sql, ascending, query.cursor.as_ref(), query.limit);
                return self.fetch_contacts(sql).await;
            }
        };
        if let Some(cursor) = &query.cursor {
            sql.push(" AND (")
                .push(sort)
                .push(", id) ")
                .push(if query.ascending { ">" } else { "<" })
                .push(" (")
                .push_bind(cursor.last_sort_ts)
                .push(", ")
                .push_bind(cursor.last_id)
                .push(")");
        }
        let direction = if query.ascending { " ASC" } else { " DESC" };
        sql.push(" ORDER BY ")
            .push(sort)
            .push(direction)
            .push(", id")
            .push(direction)
            .push(" LIMIT ")
            .push_bind(i64::from(query.limit));
        self.fetch_contacts(sql).await
    }

    async fn fetch_contacts(
        &self,
        mut sql: QueryBuilder<'_, Postgres>,
    ) -> Result<Vec<CrmContactForSoup>, CrmError> {
        // Every sort reads the viewer's teams' whole contact set before the
        // page is cut, so the read grows with the teams.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        let rows = sql
            .build_query_as::<ContactRow>()
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        tx.commit()
            .await
            .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        Ok(rows
            .into_iter()
            .map(|row| CrmContactForSoup {
                contact: CrmContact {
                    id: row.id,
                    company_id: row.company_id,
                    email: row.email,
                    name: row.name,
                    linkedin_url: row.linkedin_url,
                    role: row.role,
                    phones: row.phones,
                    hidden: row.hidden,
                    first_interaction: row.first_interaction,
                    last_interaction: row.last_interaction,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    emails: row.emails,
                    company_domain_emails: row.company_domain_emails,
                },
                team_id: row.team_id,
                company_name: row.company_name,
                viewed_at: row.viewed_at,
                private: row.private,
            })
            .collect())
    }
}

/// The name the People list shows (the contact's name, else its primary
/// address), lower-cased in ICU's root collation like Soup's name sort.
const CONTACT_NAME_KEY: &str =
    r#"lower(COALESCE(NULLIF(BTRIM(name), ''), email)) COLLATE "und-x-icu""#;

/// Seek and order a page by [`CONTACT_NAME_KEY`]: contacts with neither name
/// nor address last in both directions, equal names newest interaction
/// first, then highest id. A cursor without a name sits among the unnamed
/// contacts; a named cursor admits the unnamed ones that follow it.
fn push_name_page(
    sql: &mut QueryBuilder<'_, Postgres>,
    ascending: bool,
    cursor: Option<&CrmCompanySoupCursor>,
    limit: u16,
) {
    if let Some(cursor) = cursor {
        let tie_break = |sql: &mut QueryBuilder<'_, Postgres>| {
            sql.push("(last_interaction, id) < (")
                .push_bind(cursor.last_sort_ts)
                .push(", ")
                .push_bind(cursor.last_id)
                .push(")");
        };
        sql.push(" AND (");
        match &cursor.last_name {
            None => {
                sql.push(CONTACT_NAME_KEY).push(" IS NULL AND ");
                tie_break(sql);
            }
            Some(name) => {
                let cursor_key = |sql: &mut QueryBuilder<'_, Postgres>| {
                    sql.push("lower(")
                        .push_bind(name.clone())
                        .push(r#"::text) COLLATE "und-x-icu""#);
                };
                sql.push(CONTACT_NAME_KEY)
                    .push(" IS NULL OR ")
                    .push(CONTACT_NAME_KEY)
                    .push(if ascending { " > " } else { " < " });
                cursor_key(sql);
                sql.push(" OR (").push(CONTACT_NAME_KEY).push(" = ");
                cursor_key(sql);
                sql.push(" AND ");
                tie_break(sql);
                sql.push(")");
            }
        }
        sql.push(")");
    }
    sql.push(" ORDER BY ")
        .push(CONTACT_NAME_KEY)
        .push(if ascending {
            " ASC NULLS LAST"
        } else {
            " DESC NULLS LAST"
        })
        .push(", last_interaction DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit));
}

fn push_filter(sql: &mut QueryBuilder<'_, Postgres>, filter: &Expr<CrmContactLiteral>) {
    sql.push("(");
    match filter {
        Expr::And(a, b) | Expr::Or(a, b) => {
            push_filter(sql, a);
            sql.push(if matches!(filter, Expr::And(..)) {
                " AND "
            } else {
                " OR "
            });
            push_filter(sql, b);
        }
        // Email and company are nullable, so a literal can be NULL; treat
        // that as no match so "is not" keeps contacts without one.
        Expr::Not(inner) => {
            sql.push("NOT COALESCE(");
            push_filter(sql, inner);
            sql.push(", FALSE)");
        }
        Expr::Literal(literal) => match literal {
            CrmContactLiteral::Include => {
                sql.push("TRUE");
            }
            CrmContactLiteral::Id(id) => {
                sql.push("ct.id = ").push_bind(*id);
            }
            CrmContactLiteral::CompanyId(id) => {
                sql.push("ct.company_id = ").push_bind(*id);
            }
            CrmContactLiteral::TeamId(id) => {
                sql.push("ct.team_id = ").push_bind(*id);
            }
            CrmContactLiteral::Email(email) => {
                sql.push("LOWER(BTRIM(ct.email)) = ")
                    .push_bind(email.trim().to_lowercase());
            }
            CrmContactLiteral::Search(query) => {
                let query = query.trim().to_lowercase();
                sql.push("STRPOS(LOWER(ct.email), ")
                    .push_bind(query.clone())
                    .push(") > 0 OR STRPOS(LOWER(COALESCE(ct.name, '')), ")
                    .push_bind(query.clone())
                    .push(") > 0 OR STRPOS(LOWER(COALESCE(ct.role, '')), ")
                    .push_bind(query)
                    .push(") > 0");
            }
            CrmContactLiteral::Hidden(hidden) => {
                sql.push("(ct.hidden OR co.hidden IS TRUE) = ")
                    .push_bind(*hidden);
            }
        },
    }
    sql.push(")");
}
