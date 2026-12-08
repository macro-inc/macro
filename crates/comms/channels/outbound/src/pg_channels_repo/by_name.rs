//! A page of a user's channels in the order of the names they know them by.

use channels_core::models::{ChannelNameOrder, ChannelWithParticipants, GetChannelsByNameRequest};
use item_filters::ast::{LiteralTree, channel::ChannelLiteral};
use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};
use uuid::Uuid;

use super::{
    ChannelCandidates, ChannelListRow, build_channel_list_filter, channel_literal_state,
    drop_implied_notification_conjuncts,
};

#[cfg(test)]
mod test;

/// Names each candidate, then orders, pages and reads the page's members.
/// `{comparison}` and `{direction}` follow the [`ChannelNameOrder`].
static NAMED_PAGE: &str = include_str!("by_name/named_page.sql");

/// The candidates [`ChannelCandidates`] reads for `filter`, named and paged
/// by name.
///
/// Binds: `$1` the viewer, `$2` the page size, `$3`..`$5` the previous page's
/// last name, update time and id (all null on a first page), `$6` and `$7`
/// the first-party bots' ids and names, which have no `bots` row.
pub(super) fn build_channels_by_name_query(
    filter_ast: &LiteralTree<ChannelLiteral>,
    order: ChannelNameOrder,
) -> QueryBuilder<'static, Postgres> {
    let filter = filter_ast
        .as_deref()
        .map(|expr| drop_implied_notification_conjuncts(expr, channel_literal_state));
    let (candidates, filter) = ChannelCandidates::for_filter(filter);
    let (comparison, direction) = match order {
        ChannelNameOrder::Ascending => (">", "ASC"),
        ChannelNameOrder::Descending => ("<", "DESC"),
    };
    let mut builder = QueryBuilder::new(candidates.prefix());
    builder.push(build_channel_list_filter(filter.as_ref()));
    builder.push(candidates.close());
    builder.push(
        NAMED_PAGE
            .replace("{comparison}", comparison)
            .replace("{direction}", direction),
    );
    builder
}

/// Run [`build_channels_by_name_query`] for `req`. Each channel's `name` is
/// the name it was ordered by.
pub(super) async fn channels_by_name(
    pool: &PgPool,
    req: &GetChannelsByNameRequest,
) -> Result<Vec<ChannelWithParticipants>, rootcause::Report> {
    let (after_name, after_updated_at, after_id) = match &req.after {
        Some(after) => (
            Some(after.name.as_str()),
            Some(after.updated_at),
            Some(after.id),
        ),
        None => (None, None, None),
    };
    let (system_bot_ids, system_bot_names): (Vec<Uuid>, Vec<String>) = bot_id::SYSTEM_BOTS
        .iter()
        .map(|bot| (bot.id.as_uuid(), bot.name.to_string()))
        .unzip();

    let mut builder = build_channels_by_name_query(&req.filter, req.order);
    let query = builder
        .build()
        .bind(req.macro_id.as_ref())
        .bind(i64::from(req.limit))
        .bind(after_name)
        .bind(after_updated_at)
        .bind(after_id)
        .bind(system_bot_ids)
        .bind(system_bot_names)
        // Unnamed, like the timestamp list: planned for this viewer's rows.
        .persistent(false)
        .try_map(|row: PgRow| {
            ChannelListRow {
                id: row.try_get("id")?,
                name: Some(row.try_get("sort_name")?),
                channel_type: row.try_get("channel_type")?,
                org_id: row.try_get("org_id")?,
                team_id: row.try_get("team_id")?,
                auto_join_team: row.try_get("auto_join_team")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
                owner_id: row.try_get("owner_id")?,
                participants_json: row.try_get("participants_json")?,
                is_participant: row.try_get("is_participant")?,
            }
            .into_channel_with_participants()
        });
    // Bounded like the timestamp list: a little above Soup's 12 s client
    // timeout, since the work follows the viewer's channel count.
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *tx)
        .await?;
    let channels = query.fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(channels)
}
