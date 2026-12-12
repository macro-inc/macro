//! Tests for channel name search.

use std::collections::{BTreeSet, HashMap};

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::{Pool, Postgres};

use super::*;

const MACRO: &str = "11111111-1111-1111-1111-111111111111";
const MACRO_PLANNING: &str = "22222222-2222-2222-2222-222222222222";
const MACARONI: &str = "33333333-3333-3333-3333-333333333333";
const GABRIEL_DM: &str = "66666666-6666-6666-6666-666666666666";
const PETER_TEO_GROUP: &str = "77777777-7777-7777-7777-777777777777";
const NAMELESS_DM: &str = "88888888-8888-8888-8888-888888888888";
const CODEX_DM: &str = "99999999-9999-9999-9999-999999999999";
const DEAL_DESK_DM: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const DESIGN_DECKS: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
const HOLLIS_DM: &str = "cccccccc-cccc-cccc-cccc-cccccccccccc";
const UNKNOWN_BOT_DM: &str = "dddddddd-dddd-dddd-dddd-dddddddddddd";

const MEMBER: &str = "macro|member@test.com";
const GABRIEL: &str = "macro|gabriel@test.com";

fn channel_names(pool: &Pool<Postgres>) -> channels_outbound::channel_name::PgChannelNames {
    channels_outbound::channel_name::PgChannelNames::new(pool.clone())
}

fn user(id: &str) -> MacroUserId<Lowercase<'_>> {
    MacroUserId::parse_from_str(id).unwrap().lowercase()
}

fn ids(results: &PaginatedResult<NameSearchResult>) -> Vec<String> {
    results
        .items
        .iter()
        .map(|hit| hit.entity_id.to_string())
        .collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn member_sees_matching_channels_but_non_member_does_not(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let member_results = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Macro".to_string(),
        false,
        10,
        None,
    )
    .await?;

    assert_eq!(ids(&member_results), [MACRO_PLANNING, MACRO]);
    assert!(member_results.items.iter().all(|hit| {
        hit.entity_type == SearchEntityType::Channels
            && hit.name.contains("<macro_em>Macro</macro_em>")
    }));

    let non_member_results = search_channel_names(
        &channel_names(&pool),
        &user("macro|nonmember@test.com"),
        ChannelNameSearchScope::default(),
        "Macro".to_string(),
        false,
        10,
        None,
    )
    .await?;

    assert!(non_member_results.items.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn partial_matches_substrings_while_exact_requires_a_complete_token(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let prefix = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Mac".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&prefix), [MACARONI, MACRO_PLANNING, MACRO]);

    let infix = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "acro".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&infix), [MACRO_PLANNING, MACRO]);

    let exact_prefix = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Mac".to_string(),
        true,
        10,
        None,
    )
    .await?;
    assert!(exact_prefix.items.is_empty());

    let exact_token = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Macro".to_string(),
        true,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&exact_token), [MACRO_PLANNING, MACRO]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn former_participant_cannot_find_channel(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let results = search_channel_names(
        &channel_names(&pool),
        &user("macro|former@test.com"),
        ChannelNameSearchScope::default(),
        "Macro".to_string(),
        false,
        10,
        None,
    )
    .await?;

    assert!(results.items.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn direct_message_is_found_by_the_other_participants_name(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let by_first_name = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Gab".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&by_first_name), [GABRIEL_DM]);
    assert_eq!(
        by_first_name.items[0].name,
        "<macro_em>Gab</macro_em>riel Birman"
    );

    let by_last_name = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "birman".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&by_last_name), [GABRIEL_DM]);
    assert_eq!(
        by_last_name.items[0].name,
        "Gabriel <macro_em>Birman</macro_em>"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn direct_message_falls_back_to_the_email_local_part(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let no_user_row = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "nameless".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&no_user_row), [NAMELESS_DM]);
    assert_eq!(no_user_row.items[0].name, "<macro_em>nameless</macro_em>");

    let no_profile = search_channel_names(
        &channel_names(&pool),
        &user(GABRIEL),
        ChannelNameSearchScope::default(),
        "member".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&no_profile), [GABRIEL_DM]);
    assert_eq!(no_profile.items[0].name, "<macro_em>member</macro_em>");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn viewer_is_never_part_of_their_own_direct_message_name(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let gabriel_searching_gabriel = search_channel_names(
        &channel_names(&pool),
        &user(GABRIEL),
        ChannelNameSearchScope::default(),
        "gab".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert!(gabriel_searching_gabriel.items.is_empty());

    let member_searching_member = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "member".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert!(member_searching_member.items.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn display_name_skips_not_available_parts(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let results = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "hollis".to_string(),
        false,
        10,
        None,
    )
    .await?;

    assert_eq!(ids(&results), [HOLLIS_DM]);
    assert_eq!(results.items[0].name, "<macro_em>Hollis</macro_em>");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn unnamed_private_channel_is_found_by_any_other_participant(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let by_first_participant = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "peter".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&by_first_participant), [PETER_TEO_GROUP]);
    assert_eq!(
        by_first_participant.items[0].name,
        "<macro_em>Peter</macro_em> Chinman, Teo Nys"
    );

    let by_second_participant = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "nys".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&by_second_participant), [PETER_TEO_GROUP]);
    assert_eq!(
        by_second_participant.items[0].name,
        "Peter Chinman, Teo <macro_em>Nys</macro_em>"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn every_term_must_match_the_stored_name_or_some_other_participant(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let two_participants = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "peter teo".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&two_participants), [PETER_TEO_GROUP]);
    assert_eq!(
        two_participants.items[0].name,
        "<macro_em>Peter</macro_em> Chinman, <macro_em>Teo</macro_em> Nys"
    );

    let comma_separated = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "teo, peter".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&comma_separated), [PETER_TEO_GROUP]);

    let participants_of_different_channels = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "peter gabriel".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert!(participants_of_different_channels.items.is_empty());

    let two_words_of_a_stored_name = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Macro Plan".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&two_words_of_a_stored_name), [MACRO_PLANNING]);
    assert_eq!(
        two_words_of_a_stored_name.items[0].name,
        "<macro_em>Macro</macro_em> <macro_em>Plan</macro_em>ning"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn persona_direct_messages_are_found_by_bot_name(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let system_bot = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "codex".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&system_bot), [CODEX_DM]);
    assert_eq!(system_bot.items[0].name, "<macro_em>Codex</macro_em>");

    let owned_bot = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "deal".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&owned_bot), [DEAL_DESK_DM]);
    assert_eq!(owned_bot.items[0].name, "<macro_em>Deal</macro_em> Desk");

    let bot_without_row = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "bot".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&bot_without_row), [UNKNOWN_BOT_DM]);
    assert_eq!(bot_without_row.items[0].name, "<macro_em>Bot</macro_em>");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn channel_types_narrow_the_search(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let every_type = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "des".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&every_type), [DESIGN_DECKS, DEAL_DESK_DM]);

    let direct_messages = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope {
            channel_ids: &[],
            channel_types: &[ChannelType::DirectMessage],
            excluded_terms: &[],
        },
        "des".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&direct_messages), [DEAL_DESK_DM]);

    let group_channels = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope {
            channel_ids: &[],
            channel_types: &[ChannelType::Public, ChannelType::Private, ChannelType::Team],
            excluded_terms: &[],
        },
        "des".to_string(),
        false,
        10,
        None,
    )
    .await?;
    assert_eq!(ids(&group_channels), [DESIGN_DECKS]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn channel_ids_narrow_the_search(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let results = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope {
            channel_ids: &[MACRO.parse()?],
            channel_types: &[],
            excluded_terms: &[],
        },
        "mac".to_string(),
        false,
        10,
        None,
    )
    .await?;

    assert_eq!(ids(&results), [MACRO]);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn pages_through_mixed_named_and_direct_message_results(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let first_page = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "des".to_string(),
        false,
        1,
        None,
    )
    .await?;
    assert_eq!(ids(&first_page), [DESIGN_DECKS]);
    let SearchCursorOption::NotDone(Some(cursor)) = first_page.cursor else {
        anyhow::bail!("expected another page");
    };

    let second_page = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "des".to_string(),
        false,
        1,
        Some(cursor),
    )
    .await?;
    assert_eq!(ids(&second_page), [DEAL_DESK_DM]);
    assert!(second_page.cursor.is_done());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn blank_terms_and_thread_cursors_are_rejected(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let blank = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        " , ".to_string(),
        false,
        10,
        None,
    )
    .await;
    assert!(matches!(blank, Err(NameSearchError::EmptySearchTerm)));

    let thread_cursor = search_channel_names(
        &channel_names(&pool),
        &user(MEMBER),
        ChannelNameSearchScope::default(),
        "Macro".to_string(),
        false,
        10,
        Some(SearchMethodCursor::Thread {
            thread_id: Uuid::nil(),
            message_id: Uuid::nil(),
        }),
    )
    .await;
    assert!(matches!(
        thread_cursor,
        Err(NameSearchError::IncompatibleCursor)
    ));
    Ok(())
}

/// The SQL match and the Rust name resolution implement one rule: a channel is
/// returned exactly when the name the viewer sees contains every term.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn results_match_the_names_the_viewer_sees(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let viewer = user(MEMBER);
    let channel_ids: Vec<Uuid> = sqlx::query_scalar!(
        "SELECT channel_id FROM comms_channel_participants WHERE user_id = $1 AND left_at IS NULL",
        MEMBER
    )
    .fetch_all(&pool)
    .await?;
    let resolved_names = channels_outbound::channel_name::batch_resolve_channel_names(
        &pool,
        &channel_ids,
        MacroUserIdStr(viewer.clone()),
    )
    .await?;
    assert_eq!(resolved_names.len(), 11);

    for term in [
        "mac",
        "acro",
        "gab",
        "birman",
        "peter",
        "teo",
        "nys",
        "nameless",
        "codex",
        "deal",
        "des",
        "an",
        "hollis",
        "member",
        "peter teo",
        "macro plan",
        "bot",
        "zzz",
    ] {
        let expected: BTreeSet<Uuid> = resolved_names
            .iter()
            .filter(|(_, name)| {
                term.split([' ', ','])
                    .filter(|part| !part.is_empty())
                    .all(|part| name.to_lowercase().contains(part))
            })
            .map(|(channel_id, _)| *channel_id)
            .collect();

        let results = search_channel_names(
            &channel_names(&pool),
            &viewer,
            ChannelNameSearchScope::default(),
            term.to_string(),
            false,
            100,
            None,
        )
        .await?;

        let actual: BTreeSet<Uuid> = results.items.iter().map(|hit| hit.entity_id).collect();
        assert_eq!(actual, expected, "channels matching {term:?}");
        assert!(
            results
                .items
                .iter()
                .all(|hit| hit.name.contains("<macro_em>")),
            "every hit for {term:?} is highlighted"
        );
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel"))
)]
async fn a_left_out_word_drops_channels_whose_name_as_the_viewer_sees_it_holds_it(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let search = |term: &'static str, left_out: &'static [&'static str], exact_match: bool| {
        let pool = pool.clone();
        async move {
            let excluded_terms: Vec<String> =
                left_out.iter().map(|word| word.to_string()).collect();
            search_channel_names(
                &channel_names(&pool),
                &user(MEMBER),
                ChannelNameSearchScope {
                    excluded_terms: &excluded_terms,
                    ..ChannelNameSearchScope::default()
                },
                term.to_string(),
                exact_match,
                10,
                None,
            )
            .await
        }
    };

    let by_stored_name = search("mac", &["planning"], false).await?;
    assert_eq!(ids(&by_stored_name), [MACARONI, MACRO]);

    let by_another_participant = search("chinman", &["nys"], false).await?;
    assert!(ids(&by_another_participant).is_empty());
    let by_nobody_in_it = search("chinman", &["gabriel"], false).await?;
    assert_eq!(ids(&by_nobody_in_it), [PETER_TEO_GROUP]);

    // A left-out word matches as the search's own words do: a substring, or
    // a whole word in an exact search.
    let partial = search("macro", &["plan"], false).await?;
    assert_eq!(ids(&partial), [MACRO]);
    let exact = search("macro", &["plan"], true).await?;
    assert_eq!(ids(&exact), [MACRO_PLANNING, MACRO]);
    Ok(())
}

const LAUNCH: &str = "d1000000-0000-0000-0000-000000000001";
const ANA_DM: &str = "d1000000-0000-0000-0000-000000000002";
const BO_GROUP: &str = "d1000000-0000-0000-0000-000000000003";

const VIEWER: &str = "macro|viewer@example.com";

async fn search_as(
    pool: &Pool<Postgres>,
    searcher: &str,
    term: &str,
    excluded_terms: &[String],
    exact_match: bool,
) -> Result<PaginatedResult<NameSearchResult>, NameSearchError> {
    search_channel_names(
        &channel_names(pool),
        &user(searcher),
        ChannelNameSearchScope {
            excluded_terms,
            ..ChannelNameSearchScope::default()
        },
        term.to_string(),
        exact_match,
        10,
        None,
    )
    .await
}

/// A word holding `@` finds the channels and DMs the searcher shares with a
/// member whose address holds it, whatever its case; each keeps its own name,
/// unmarked.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel_members"))
)]
async fn a_members_address_finds_the_channels_shared_with_them(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    for term in ["ana@example.com", "ANA@Example.COM", "ana@", "na@exa"] {
        let results = search_as(&pool, VIEWER, term, &[], false).await?;
        assert_eq!(
            ids(&results),
            [ANA_DM, LAUNCH],
            "channels matching {term:?}"
        );
        let names: Vec<&str> = results.items.iter().map(|hit| hit.name.as_str()).collect();
        assert_eq!(names, ["Ana Lima", "Launch"]);
    }

    let everyone = search_as(&pool, VIEWER, "@example.com", &[], false).await?;
    assert_eq!(ids(&everyone), [BO_GROUP, ANA_DM, LAUNCH]);

    // An address and a name narrow each other.
    let bo_in_launch = search_as(&pool, VIEWER, "launch bo@", &[], false).await?;
    assert_eq!(ids(&bo_in_launch), [LAUNCH]);

    // An exact search takes the whole address.
    let whole = search_as(&pool, VIEWER, "ana@example.com", &[], true).await?;
    assert_eq!(ids(&whole), [ANA_DM, LAUNCH]);
    let part = search_as(&pool, VIEWER, "ana@example", &[], true).await?;
    assert!(ids(&part).is_empty());

    // A left-out address drops every channel that member is in.
    let without_ana = search_as(
        &pool,
        VIEWER,
        "@example.com",
        &["ana@example.com".to_string()],
        false,
    )
    .await?;
    assert_eq!(ids(&without_ana), [BO_GROUP]);
    Ok(())
}

/// An address never reveals a channel the searcher isn't in or has left, and
/// the searcher's own address names nothing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("channel_members"))
)]
async fn an_address_never_reveals_a_channel_the_searcher_is_not_in(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    for (searcher, term, expected) in [
        (VIEWER, "outsider@example.com", &[][..]),
        (VIEWER, "viewer@example.com", &[]),
        ("macro|outsider@example.com", "viewer@example.com", &[]),
        ("macro|bo@example.com", "ana@example.com", &[LAUNCH]),
    ] {
        let results = search_as(&pool, searcher, term, &[], false).await?;
        assert_eq!(ids(&results), expected, "{searcher} searching {term:?}");
    }
    Ok(())
}

/// Every field of the `search_channel_names` span, as recorded when it opens.
#[derive(Clone, Default)]
struct ChannelSearchSpanFields(
    std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<&'static str, String>>>,
);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for ChannelSearchSpanFields {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if attrs.metadata().name() == "search_channel_names" {
            attrs.record(&mut FieldValues(
                &mut self.0.lock().expect("span fields lock poisoned"),
            ));
        }
    }
}

struct FieldValues<'a>(&'a mut std::collections::BTreeMap<&'static str, String>);

impl tracing::field::Visit for FieldValues<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name(), format!("{value:?}"));
    }
}

/// The channel name search span says how the search was scoped and sized,
/// never who searched: a user id is an email address.
#[sqlx::test]
async fn the_search_span_leaves_out_the_user_id() {
    use tracing_subscriber::layer::SubscriberExt as _;

    let fields = ChannelSearchSpanFields::default();
    let _guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(fields.clone()));
    tracing::callsite::rebuild_interest_cache();
    let db = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/unused")
        .expect("a lazy pool never connects");
    let user_id = MacroUserId::parse_from_str("macro|searcher@example.com")
        .map(|l| l.lowercase())
        .unwrap();

    let result = search_channel_names(
        &channel_names(&db),
        &user_id,
        ChannelNameSearchScope::default(),
        " , ".to_string(),
        false,
        10,
        None,
    )
    .await;

    assert!(matches!(result, Err(NameSearchError::EmptySearchTerm)));
    let span = fields.0.lock().expect("span fields lock poisoned").clone();
    assert_eq!(
        span.get("term_len").map(String::as_str),
        Some("3"),
        "{span:?}"
    );
    assert!(!span.contains_key("user_id"), "{span:?}");
    assert!(span.values().all(|value| !value.contains('@')), "{span:?}");
}

/// The error Postgres answers a statement it cancelled for running past its
/// `statement_timeout`.
async fn cancelled_statement(pool: &Pool<Postgres>) -> sqlx::Error {
    let mut transaction = pool.begin().await.unwrap();
    sqlx::raw_sql("SET LOCAL statement_timeout = '1ms'")
        .execute(&mut *transaction)
        .await
        .unwrap();
    sqlx::raw_sql("SELECT pg_sleep(1)")
        .execute(&mut *transaction)
        .await
        .unwrap_err()
}

/// A database error that is not a timeout.
async fn division_by_zero(pool: &Pool<Postgres>) -> sqlx::Error {
    sqlx::raw_sql("SELECT 1 / 0")
        .execute(pool)
        .await
        .unwrap_err()
}

/// A statement Postgres cancels for running past its timeout is a timed-out
/// search, which unified search leaves out instead of failing on; any other
/// database error stays one.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_cancelled_statement_is_a_timed_out_search(pool: Pool<Postgres>) {
    assert!(matches!(
        crate::database_error(cancelled_statement(&pool).await),
        NameSearchError::TimedOut
    ));
    assert!(matches!(
        crate::database_error(division_by_zero(&pool).await),
        NameSearchError::DatabaseError(_)
    ));
}

/// Channel names whose name match answers one given error.
struct MatchFails(std::sync::Mutex<Option<sqlx::Error>>);

impl ChannelNames for MatchFails {
    type Err = sqlx::Error;

    fn batch_resolve_channel_names<'a>(
        &'a self,
        _: &'a [Uuid],
        _: MacroUserIdStr<'a>,
    ) -> channels_core::channel_names::ChannelNamesFuture<'a, HashMap<Uuid, String>, sqlx::Error>
    {
        unreachable!("no channel matched, so no name is resolved")
    }

    fn resolve_channel_name_for_viewers<'a>(
        &'a self,
        _: Uuid,
        _: &'a [MacroUserIdStr<'a>],
    ) -> channels_core::channel_names::ChannelNamesFuture<
        'a,
        HashMap<MacroUserIdStr<'static>, String>,
        sqlx::Error,
    > {
        unreachable!("a name search resolves no single channel")
    }

    fn match_channel_names<'a>(
        &'a self,
        _: channels_core::channel_names::ChannelNameSearch<'a>,
    ) -> channels_core::channel_names::ChannelNamesFuture<
        'a,
        Vec<channels_core::channel_names::ChannelNameMatch>,
        sqlx::Error,
    > {
        let error = self.0.lock().unwrap().take().expect("one name match");
        Box::pin(async move { Err(error) })
    }
}

/// The `outcome` the `search_channel_names` span records, and every error
/// logged while it runs.
#[derive(Clone, Default)]
struct OutcomeAndErrors(std::sync::Arc<std::sync::Mutex<(Option<String>, usize)>>);

impl<S: tracing::Subscriber + for<'l> tracing_subscriber::registry::LookupSpan<'l>>
    tracing_subscriber::Layer<S> for OutcomeAndErrors
{
    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if ctx
            .span(id)
            .is_some_and(|span| span.name() == "search_channel_names")
        {
            let mut recorded = std::collections::BTreeMap::new();
            values.record(&mut FieldValues(&mut recorded));
            if let Some(outcome) = recorded.remove("outcome") {
                self.0.lock().unwrap().0 = Some(outcome.trim_matches('"').to_string());
            }
        }
    }

    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if *event.metadata().level() == tracing::Level::ERROR {
            self.0.lock().unwrap().1 += 1;
        }
    }
}

/// A search that runs out of time is an outcome unified search handles: the
/// span records it, and nothing is logged as an error, so error rates don't
/// count it. Any other failure is still logged as one.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_timed_out_search_is_an_outcome_not_an_error(pool: Pool<Postgres>) {
    use tracing_subscriber::layer::SubscriberExt as _;

    let user_id = user(VIEWER);
    for (error, expected, outcome, errors) in [
        (
            cancelled_statement(&pool).await,
            "timed out",
            "timed_out",
            0,
        ),
        (division_by_zero(&pool).await, "failed", "failed", 1),
    ] {
        let capture = OutcomeAndErrors::default();
        let _guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(capture.clone()));
        // A second live dispatcher keeps another test's thread from caching
        // this callsite as never enabled.
        let _second = tracing::Dispatch::new(tracing_subscriber::registry());
        tracing::callsite::rebuild_interest_cache();

        let result = search_channel_names(
            &MatchFails(std::sync::Mutex::new(Some(error))),
            &user_id,
            ChannelNameSearchScope::default(),
            "ana".to_string(),
            false,
            10,
            None,
        )
        .await;

        assert_eq!(
            matches!(result, Err(NameSearchError::TimedOut)),
            expected == "timed out",
            "{result:?}"
        );
        let (recorded, logged) = capture.0.lock().unwrap().clone();
        assert_eq!(recorded.as_deref(), Some(outcome));
        assert_eq!(logged, errors, "errors logged when the search {expected}");
    }
}
