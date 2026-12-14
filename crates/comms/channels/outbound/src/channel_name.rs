//! Viewer-aware channel names, backed by Postgres: batch resolution and name
//! search share one rule. A channel is known by its stored name when it has
//! one. DMs and unnamed private channels are known by the *other*
//! participants: people by `first_name last_name` from `macro_user_info`
//! (skipping `N/A` parts) or else the local part of their email, bots by their
//! registry name or `bots` row. Unnamed public and team channels fall back to
//! `#<id prefix>`. [`match_channel_names`] applies the same rule in SQL, so a
//! search finds exactly the channels whose resolved name the viewer would
//! recognise.

use std::collections::{HashMap, HashSet};

use bot_id::BotId;
use macro_user_id::{cowlike::CowLike, email::ReadEmailParts, user_id::MacroUserIdStr};
use sqlx::PgPool;
use uuid::Uuid;

use super::pg_channels_repo::{
    load_bot_display_names, load_user_display_names, principal_display_name,
};
use channels_core::channel_names::{
    ChannelNameMatch, ChannelNameSearch, ChannelNames, ChannelNamesFuture,
};
use channels_core::models::{ChannelType, NameLookup};

/// Batch-resolve display names for a list of channel ids from the perspective
/// of `viewer_user_id`. The viewer is only used to pick the right "other
/// person" for DM channels; it is not an authorization check.
///
/// Channels the query can't find simply have no entry in the returned map.
#[tracing::instrument(skip_all, fields(channel_count = channel_ids.len()), err)]
pub async fn batch_resolve_channel_names<'a>(
    pool: &PgPool,
    channel_ids: &[Uuid],
    viewer_user_id: MacroUserIdStr<'a>,
) -> Result<HashMap<Uuid, String>, sqlx::Error> {
    if channel_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let channels = load_channels(pool, channel_ids).await?;
    let names = load_viewer_dependent_names(pool, &channels).await?;

    Ok(channels
        .iter()
        .map(|(channel_id, (name, channel_type))| {
            let resolved_name = names.resolve(
                *channel_type,
                name.as_deref(),
                *channel_id,
                viewer_user_id.as_ref(),
            );
            (*channel_id, resolved_name)
        })
        .collect())
}

/// Resolve the display name of one channel from the perspective of each of
/// `viewer_user_ids`, keyed by viewer.
///
/// DM and unnamed private channels are named after the *other* participants,
/// so the same channel reads differently to each member: to the caller a DM
/// is named after the callee, and to the callee it is named after the caller.
/// Use this when addressing several users about one channel (e.g. notifying
/// channel members) so each sees the name they know the channel by.
///
/// Returns an empty map when the channel does not exist. The viewer is not an
/// authorization check.
#[tracing::instrument(skip(pool), err)]
pub async fn resolve_channel_name_for_viewers<'a>(
    pool: &PgPool,
    channel_id: Uuid,
    viewer_user_ids: &[MacroUserIdStr<'a>],
) -> Result<HashMap<MacroUserIdStr<'static>, String>, sqlx::Error> {
    if viewer_user_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let channels = load_channels(pool, &[channel_id]).await?;
    let Some((name, channel_type)) = channels.get(&channel_id) else {
        return Ok(HashMap::new());
    };
    let names = load_viewer_dependent_names(pool, &channels).await?;

    Ok(viewer_user_ids
        .iter()
        .map(|viewer| {
            let resolved_name =
                names.resolve(*channel_type, name.as_deref(), channel_id, viewer.as_ref());
            (viewer.clone().into_owned(), resolved_name)
        })
        .collect())
}

/// Channels, newest `updated_at` first, whose name as the viewer sees it
/// matches every pattern of `search` and none of its excluded patterns: each
/// pattern must match the stored name, the display name of some participant
/// other than the viewer, or the address of some other member, so a two-term
/// search finds an unnamed group by two of its members, and one excluded
/// pattern matching any of them leaves the channel out. With
/// `outside_members`, a named channel also matches through its outside
/// members, as `channels_core::outside_members` lists them: their name, their
/// address's local part, or their work domain.
/// Only the viewer's active participations are considered, which also scopes
/// the search to channels the viewer may see: a member's address never
/// reaches a channel the viewer is not in.
#[tracing::instrument(
    skip_all,
    fields(
        pattern_count = search.patterns.len(),
        member_address_pattern_count = search
            .patterns
            .iter()
            .chain(search.excluded_patterns)
            .filter(|pattern| pattern.member_address.is_some())
            .count(),
        channel_types = ?search.channel_types,
        channel_id_count = search.channel_ids.len(),
        limit = search.limit,
        result_count = tracing::field::Empty,
        channels_probed = tracing::field::Empty,
        member_scans = tracing::field::Empty,
        member_names_read = tracing::field::Empty,
        outcome = tracing::field::Empty,
    )
)]
pub async fn match_channel_names(
    pool: &PgPool,
    search: ChannelNameSearch<'_>,
) -> Result<Vec<ChannelNameMatch>, sqlx::Error> {
    let matches = find_channel_name_matches(pool, search, OUTSIDER_CANDIDATES_MIN_CHANNELS).await;
    record_search_outcome(&matches);
    matches
}

/// A viewer in at least this many channels has a search first find the people
/// each term names, and probe only the named channels they are in
/// (`match_channel_names.sql`). Probing each of fewer channels reads fewer
/// rows than that lookup.
const OUTSIDER_CANDIDATES_MIN_CHANNELS: i64 = 500;

/// Postgres cancelled the statement: it ran past its `statement_timeout`.
const QUERY_CANCELED: &str = "57014";

/// Whether Postgres cancelled the statement for running past its time limit.
fn timed_out(error: &sqlx::Error) -> bool {
    matches!(
        error,
        sqlx::Error::Database(database) if database.code().as_deref() == Some(QUERY_CANCELED)
    )
}

/// Records how a channel name search ended on the current span. Running out
/// of time is an outcome its callers handle, so only another failure is
/// logged as an error.
fn record_search_outcome<T>(result: &Result<T, sqlx::Error>) {
    let outcome = match result {
        Ok(_) => "matched",
        Err(error) if timed_out(error) => "timed_out",
        Err(error) => {
            tracing::error!(error = %error, "channel name search failed");
            "failed"
        }
    };
    tracing::Span::current().record("outcome", outcome);
}

async fn find_channel_name_matches(
    pool: &PgPool,
    search: ChannelNameSearch<'_>,
    outsider_candidates_min_channels: i64,
) -> Result<Vec<ChannelNameMatch>, sqlx::Error> {
    if search.patterns.is_empty() || search.limit <= 0 {
        return Ok(Vec::new());
    }
    let channel_types: Vec<String> = search
        .channel_types
        .iter()
        .map(ToString::to_string)
        .collect();
    let (after_updated_at, after_channel_id) = match search.after {
        Some((updated_at, channel_id)) => (Some(updated_at), Some(channel_id)),
        None => (None, None),
    };
    // First-party bots have no `bots` row; their names come from the registry.
    let (system_bot_ids, system_bot_names): (Vec<Uuid>, Vec<String>) = bot_id::SYSTEM_BOTS
        .iter()
        .map(|bot| (bot.id.as_uuid(), bot.name.to_string()))
        .unzip();

    let (patterns, member_address_patterns): (Vec<&str>, Vec<Option<&str>>) = search
        .patterns
        .iter()
        .map(|pattern| (pattern.name.as_str(), pattern.member_address.as_deref()))
        .unzip();
    let (excluded_patterns, excluded_member_address_patterns): (Vec<&str>, Vec<Option<&str>>) =
        search
            .excluded_patterns
            .iter()
            .map(|pattern| (pattern.name.as_str(), pattern.member_address.as_deref()))
            .unzip();

    let viewer_domain = search
        .viewer_user_id
        .email_part()
        .domain_part()
        .to_ascii_lowercase();
    let viewer_work_domain =
        (!generic_email_domains::is_generic_email_domain(&viewer_domain)).then_some(viewer_domain);
    let query = sqlx::query_file!(
        "src/channel_name/match_channel_names.sql",
        search.viewer_user_id.as_ref(),
        search.channel_ids,
        &channel_types,
        after_updated_at,
        after_channel_id,
        &patterns as &[&str],
        search.regex_patterns,
        &system_bot_ids,
        &system_bot_names,
        search.limit,
        &excluded_patterns as &[&str],
        &member_address_patterns as &[Option<&str>],
        &excluded_member_address_patterns as &[Option<&str>],
        viewer_work_domain.as_deref(),
        generic_email_domains::GENERIC_EMAIL_DOMAINS as &[&str],
        outsider_candidates_min_channels,
        search.outside_members,
    );
    // A short or very common term still reads the members of each of the
    // viewer's named channels, whose number has no bound: a viewer in a great
    // many channels must not hold a replica connection long.
    let mut transaction = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    let before = probe_counts(&mut transaction).await?;
    let rows = query.fetch_all(&mut *transaction).await?;
    let after = probe_counts(&mut transaction).await?;
    transaction.commit().await?;
    let span = tracing::Span::current();
    span.record("result_count", rows.len());
    span.record("channels_probed", after.channels - before.channels);
    span.record("member_scans", after.members - before.members);
    span.record("member_names_read", after.names - before.names);

    Ok(rows
        .into_iter()
        .map(|row| ChannelNameMatch {
            channel_id: row.id,
            updated_at: row.updated_at,
        })
        .collect())
}

/// Index reads of the tables a channel name search walks, as this session
/// has counted them so far: the work grows with them, not with the result.
struct ProbeCounts {
    /// The viewer's channels looked up.
    channels: i64,
    /// Member listings read: one per probed channel and kind of probe, and
    /// one per person a term names before outside members are probed.
    members: i64,
    /// Profile names read, for unnamed channels and outside members, and the
    /// name lookup of each term that names people first.
    names: i64,
}

/// [`ProbeCounts`] from the session's not yet reported table statistics. They
/// carry earlier transactions' reads until reported, so a search records the
/// difference across its statement. One catalog lookup by key, well under a
/// millisecond.
async fn probe_counts(connection: &mut sqlx::PgConnection) -> Result<ProbeCounts, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT
            COALESCE(sum(idx_scan) FILTER (WHERE relid = 'comms_channels'::regclass), 0)::bigint AS "channels!",
            COALESCE(sum(idx_scan) FILTER (WHERE relid = 'comms_channel_participants'::regclass), 0)::bigint AS "members!",
            COALESCE(sum(idx_scan) FILTER (WHERE relid = 'macro_user_info'::regclass), 0)::bigint AS "names!"
        FROM pg_stat_xact_user_tables
        WHERE relid IN (
            'comms_channels'::regclass,
            'comms_channel_participants'::regclass,
            'macro_user_info'::regclass
        )
        "#
    )
    .fetch_one(connection)
    .await?;
    Ok(ProbeCounts {
        channels: row.channels,
        members: row.members,
        names: row.names,
    })
}

type LoadedChannels = HashMap<Uuid, (Option<String>, ChannelType)>;

async fn load_channels(pool: &PgPool, channel_ids: &[Uuid]) -> Result<LoadedChannels, sqlx::Error> {
    let channel_rows = sqlx::query!(
        r#"
        SELECT id, name, channel_type as "channel_type!: ChannelType"
        FROM comms_channels
        WHERE id = ANY($1)
        "#,
        channel_ids,
    )
    .fetch_all(pool)
    .await?;

    Ok(channel_rows
        .into_iter()
        .map(|r| (r.id, (r.name, r.channel_type)))
        .collect())
}

/// Participants and display names of the channels whose name depends on who
/// is looking (DMs and unnamed private channels).
#[derive(Default)]
struct ViewerDependentNames {
    participants_by_channel: HashMap<Uuid, Vec<String>>,
    user_names: NameLookup,
    bot_names: HashMap<BotId, String>,
}

impl ViewerDependentNames {
    fn resolve(
        &self,
        channel_type: ChannelType,
        stored_name: Option<&str>,
        channel_id: Uuid,
        viewer_user_id: &str,
    ) -> String {
        let participants = self
            .participants_by_channel
            .get(&channel_id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        resolve_channel_name(
            channel_type,
            stored_name,
            channel_id,
            viewer_user_id,
            participants,
            &self.user_names,
            &self.bot_names,
        )
    }
}

async fn load_viewer_dependent_names(
    pool: &PgPool,
    channels: &LoadedChannels,
) -> Result<ViewerDependentNames, sqlx::Error> {
    let needs_participants: Vec<Uuid> = channels
        .iter()
        .filter(|(_, (name, ct))| {
            matches!(ct, ChannelType::DirectMessage)
                || (matches!(ct, ChannelType::Private)
                    && name.as_ref().is_none_or(|n| n.trim().is_empty()))
        })
        .map(|(id, _)| *id)
        .collect();

    if needs_participants.is_empty() {
        return Ok(ViewerDependentNames::default());
    }

    let participant_rows = sqlx::query!(
        r#"
        SELECT channel_id, user_id
        FROM comms_channel_participants
        WHERE channel_id = ANY($1) AND left_at IS NULL
        "#,
        &needs_participants
    )
    .fetch_all(pool)
    .await?;

    let mut participants_by_channel: HashMap<Uuid, Vec<String>> = HashMap::new();
    let mut user_ids: HashSet<MacroUserIdStr<'static>> = HashSet::new();
    let mut bot_ids: HashSet<BotId> = HashSet::new();
    for row in participant_rows {
        if let Ok(user_id) = MacroUserIdStr::try_from(row.user_id.clone()) {
            user_ids.insert(user_id);
        } else if let Ok(bot) = bot_id::BotIdStr::parse_from_str(&row.user_id) {
            bot_ids.insert(bot.bot_id());
        }
        participants_by_channel
            .entry(row.channel_id)
            .or_default()
            .push(row.user_id);
    }
    let user_ids: Vec<MacroUserIdStr<'static>> = user_ids.into_iter().collect();
    let bot_ids: Vec<BotId> = bot_ids.into_iter().collect();
    let user_names = load_user_display_names(pool, &user_ids).await?;
    let bot_names = load_bot_display_names(pool, &bot_ids).await?;

    Ok(ViewerDependentNames {
        participants_by_channel,
        user_names,
        bot_names,
    })
}

fn resolve_channel_name(
    channel_type: ChannelType,
    stored_name: Option<&str>,
    channel_id: Uuid,
    viewer_user_id: &str,
    participants: &[String],
    user_names: &NameLookup,
    bot_names: &HashMap<BotId, String>,
) -> String {
    if let Some(name) = stored_name.filter(|name| !name.trim().is_empty()) {
        return name.to_string();
    }

    let other_names = || {
        participants
            .iter()
            .filter(|principal| principal.as_str() != viewer_user_id)
            .filter_map(|principal| principal_display_name(principal, user_names, bot_names))
    };
    match channel_type {
        ChannelType::Public | ChannelType::Team => format!("#{}", &channel_id.to_string()[..8]),
        ChannelType::Private => {
            let mut names: Vec<String> = other_names().collect();
            names.sort();
            if names.is_empty() {
                "Private channel".to_string()
            } else {
                names.join(", ")
            }
        }
        ChannelType::DirectMessage => other_names()
            .next()
            .unwrap_or_else(|| "Direct message".to_string()),
    }
}

#[cfg(test)]
mod test;

/// [`ChannelNames`] over Postgres: the three queries above, run on one pool.
#[derive(Clone)]
pub struct PgChannelNames {
    pool: PgPool,
}

impl PgChannelNames {
    /// Resolve names with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl ChannelNames for PgChannelNames {
    type Err = sqlx::Error;

    fn batch_resolve_channel_names<'a>(
        &'a self,
        channel_ids: &'a [Uuid],
        viewer_user_id: MacroUserIdStr<'a>,
    ) -> ChannelNamesFuture<'a, HashMap<Uuid, String>, Self::Err> {
        Box::pin(batch_resolve_channel_names(
            &self.pool,
            channel_ids,
            viewer_user_id,
        ))
    }

    fn resolve_channel_name_for_viewers<'a>(
        &'a self,
        channel_id: Uuid,
        viewer_user_ids: &'a [MacroUserIdStr<'a>],
    ) -> ChannelNamesFuture<'a, HashMap<MacroUserIdStr<'static>, String>, Self::Err> {
        Box::pin(resolve_channel_name_for_viewers(
            &self.pool,
            channel_id,
            viewer_user_ids,
        ))
    }

    fn match_channel_names<'a>(
        &'a self,
        search: ChannelNameSearch<'a>,
    ) -> ChannelNamesFuture<'a, Vec<ChannelNameMatch>, Self::Err> {
        Box::pin(match_channel_names(&self.pool, search))
    }
}
