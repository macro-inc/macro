//! Query for the users who can see a CRM company or contact.

use entity_kind::EntityType;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Members of the team that owns a CRM company or contact. Plain members lose
/// sight of a hidden record (a contact is hidden if it or its company is);
/// admins and owners keep it. A private record, or a contact of a private
/// company, reaches only the member who owns it. Both match per-user CRM
/// access (`crm_company_access`, `crm_contact_access`).
#[tracing::instrument(err, skip(pool))]
pub async fn get_crm_entity_users(
    pool: &PgPool,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<Vec<MacroUserIdStr<'static>>, sqlx::Error> {
    let users = match entity_type {
        EntityType::CrmCompany => {
            sqlx::query_scalar!(
                r#"
                SELECT tu.user_id
                FROM crm_companies c
                JOIN team_user tu ON tu.team_id = c.team_id
                WHERE c.id = $1
                  AND (tu.crm_access OR tu.team_role <> 'member')
                  AND (NOT c.hidden OR tu.team_role <> 'member')
                  AND (c.visibility = 'team' OR c.user_id = tu.user_id)
                "#,
                entity_id
            )
            .fetch_all(pool)
            .await?
        }
        EntityType::CrmContact => {
            sqlx::query_scalar!(
                r#"
                SELECT tu.user_id
                FROM crm_contacts ct
                LEFT JOIN crm_companies c ON c.id = ct.company_id
                JOIN team_user tu ON tu.team_id = ct.team_id
                WHERE ct.id = $1
                  AND (tu.crm_access OR tu.team_role <> 'member')
                  AND (NOT (ct.hidden OR c.hidden IS TRUE) OR tu.team_role <> 'member')
                  AND (ct.visibility = 'team' OR ct.user_id = tu.user_id)
                  AND (
                      ct.company_id IS NULL
                      OR (c.team_id = ct.team_id AND (c.visibility = 'team' OR c.user_id = tu.user_id))
                  )
                "#,
                entity_id
            )
            .fetch_all(pool)
            .await?
        }
        _ => vec![],
    };
    Ok(users
        .into_iter()
        .filter_map(|u| {
            MacroUserIdStr::parse_from_str(u.as_str())
                .ok()
                .map(|u| u.into_owned())
        })
        .collect())
}
