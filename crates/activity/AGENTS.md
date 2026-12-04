# activity

## What it is

Shared infrastructure behind activity feeds, entity timelines and attribution
sorts: one durable `activity_events` row per "a principal did something to an
entity". Domain crates decide what counts as activity; this crate owns the
vocabulary, storage, reads and realtime distribution, plus `user_last_seen`.

## Start here

- `src/domain/models.rs`: `Action`, `Activity` and the `DomainActivity`
  contract every domain crate implements.
- `src/domain/service.rs` + `src/domain/ports.rs`: ingest and query service.
- `src/outbound/pg_activity_repo.rs`: the `activity_events` table;
  `src/outbound/pg_activity_repo/team_feed.sql`: teammate feed visibility.
- `src/inbound/kafka_consumer.rs` + `src/outbound/activity_topic_consumer.rs`:
  generic consumer wired to per-domain mappings.
- `src/domain/activity_range.rs` + `src/inbound/axum_router.rs`: `GET /activity`
  (the user's own activity, read by the SDK's `macro.activity.mine()`).
- `src/outbound/pg_activity_repo/user_activity.rs`: `UserActivity::is_active`,
  the check per-user background jobs ask before working for someone.

## Scope

- Not here: what counts as activity in a domain. Domain crates depend on this
  with `default-features = false` (models only) and map their own events; the
  hosting service declares topics and dispatches.

## Boundaries

- Depends on: `macro_event_broker`, `macro_event_topics`, `channel_sender`,
  `model-entity`, `model_owner`.
- Used by: most domain crates with activity surfaces, `ai_tools` (presence and
  14-day activity), `connection_gateway` (`SeenLog`), `email_focus_worker`
  (7-day `UserActivity`).

## Recipes

- New activity source: implement `DomainActivity` for the domain's event → map
  it in the domain's consumer → register the topic in the hosting service. A new
  entity type stays out of the team feed until `team_feed.sql` has a case for it.
- New feed or timeline query: `src/domain/timeline.rs` or
  `src/domain/overview.rs` → `src/domain/ports.rs` →
  `src/outbound/pg_activity_repo.rs`.

## Checks

- `cargo test -p activity --features reads` (`SQLX_OFFLINE` unset); without
  `reads` the tests in `src/domain/activity_range/test.rs` don't compile in.

## Gotchas

- `team_feed.sql` mirrors `EntityAccessService::get_users_by_entity`, and
  `is_active` repeats `idx_activity_events_own`'s predicate; change each pair
  together.
- Active means seen (a signed-in client) or acted by the user themselves; views,
  appearance changes, code-mode runs and agent work don't count.
- Appearance history: commit it with `AppearanceUpdate` and
  `pg_activity_repo::insert_activities` in the entity transaction; broker events
  must not insert duplicates. Keep appearance changes out of feeds, totals and
  attribution recency.
- Activity reads keep `agent_correlation_id` and nullable `agent_verb`; a
  trigger stamps `agent_session_id`, so writers never set it. Correlated rows
  also publish `SessionRecorded` for session subscribers.
- The activity topic schema stays v2: add a new event kind instead of reshaping
  one, since consumers drop frames of another version.
- Purges are announced only to people who may still show the activity, read in
  the deleting statement (`src/outbound/pg_activity_repo/purge.sql`), split at
  `MAX_PURGE_EVENT_IDS`, through a channel apart from the bounded update queue.
- `src/domain/visible_reads.rs` owns current project and CRM visibility for
  reads; compose it with the primary-backed
  `src/outbound/entity_access_audience.rs`. Keep raw cursors when filtering.
- External chats are excluded from activity ranking and Soup.

## Related

- Docs: `docs/architecture/agent-activity-correlation.md`
- Rules: `.agents/rules/rust/architecture.md` · `.agents/rules/rust/db.md`
