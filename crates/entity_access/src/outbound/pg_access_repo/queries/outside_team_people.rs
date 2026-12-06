//! The people outside a viewer's team who can open one entity, read from
//! `entity_access`.

#[cfg(test)]
mod test;

use macro_user_id::user_id::MacroUserIdStr;
use macro_user_id::{cowlike::CowLike, lowercased::Lowercase, user_id::MacroUserId};
use model_entity::EntityType;
use sqlx::PgPool;
use uuid::Uuid;

/// The most named grants of one entity considered, the newest first.
const MAX_NAMED_GRANTS: i64 = 200;
/// The most channels of one entity whose members are considered, those it
/// was shared into most recently first.
const MAX_CHANNELS: i64 = 20;
/// The most members of one channel considered, the first by id.
const MAX_MEMBERS_PER_CHANNEL: i64 = 1000;

/// The people outside `viewer`'s team that `entity` is shared with by name or
/// through a channel `viewer` is in, at most `limit`, in the order of
/// `people.sql`. Runs read-only under a 5 s `statement_timeout`.
#[tracing::instrument(err, skip(pool, viewer), fields(person_count = tracing::field::Empty))]
pub async fn get_outside_team_people(
    pool: &PgPool,
    viewer: &MacroUserId<Lowercase<'_>>,
    entity_id: Uuid,
    entity_type: EntityType,
    limit: u8,
) -> Result<Vec<MacroUserIdStr<'static>>, sqlx::Error> {
    let mut transaction = pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    let people = sqlx::query_file_scalar!(
        "src/outbound/pg_access_repo/queries/outside_team_people/people.sql",
        entity_id,
        entity_type.as_ref(),
        viewer.as_ref(),
        i64::from(limit),
        MAX_NAMED_GRANTS,
        MAX_CHANNELS,
        MAX_MEMBERS_PER_CHANNEL,
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;

    let people: Vec<_> = people
        .iter()
        .filter_map(|id| {
            MacroUserIdStr::parse_from_str(id)
                .ok()
                .map(|user| user.into_owned())
        })
        .collect();
    tracing::Span::current().record("person_count", people.len());
    Ok(people)
}
