# activity

## What it is

Shared infrastructure behind activity feeds, entity timelines, and
attribution sorts across the product (Soup, Documents, Forms, Databases,
Initiative, and more): one durable `activity_events` row per "a principal
did something to an entity." Domain crates decide what counts as activity
in their own domain; this crate owns the vocabulary, storage, and
distribution.

## Start here

- `src/domain/models.rs`: `Action`, `Activity`, and the `DomainActivity`
  contract every domain crate implements.
- `src/domain/service.rs` + `src/domain/ports.rs`: the ingest/query service
  and the ports it depends on.
- `src/outbound/pg_activity_repo.rs`: the single `activity_events` table.
- Use `AppearanceUpdate` and `pg_activity_repo::insert_activities` to commit attributed appearance history in the entity transaction; the adapter preserves agent correlation and SDK verbs, and appearance broker events must not insert duplicate history. `pg_activity_repo::appearance_changes_exceed` reads, in the same transaction, whether an entity's history holds more appearance changes than the domain counted, reading at most one entry past that count.
- `src/inbound/kafka_consumer.rs` + `src/outbound/activity_topic_consumer.rs`:
  generic Kafka consumer wired to per-domain event mappings.
- `src/domain/activity_range.rs` (`reads`) and `src/inbound/axum_router.rs`
  (`axum`, mounted by cognition): `GET /activity`, the acting user's own
  activity through `ReadActivityResponse::read`, which the SDK's
  `macro.activity.mine()` reads. There is no direct AI tool for it.
- `UserActivity::is_active(user, since)` (`src/outbound/pg_activity_repo/user_activity.rs`):
  the check a per-user background job asks before spending work on someone.
  Active means seen (a signed-in client open, in `user_last_seen`, which the
  connection gateway writes through `SeenLog` on connect and hourly) or acted
  (an activity the user made themselves, not through a code-mode run; views
  and appearance changes don't count), read from `idx_activity_events_own`.
  Agent and bot work for the user doesn't count. The check repeats that
  index's predicate; change both together.

## Scope

- Owns: the `Action` vocabulary, the `Activity`/`ActivityRecord` row shape,
  feeds/timeline/overview queries, and realtime distribution of new activity.
  It also owns `user_last_seen`, the seen time the activity check reads.
- Not here: deciding what counts as activity in a given domain — each domain
  crate depends on this with `default-features = false` (models only) and
  implements its own event → `DomainActivity` mapping; the hosting service
  declares consumed topics and dispatches.
- Keep appearance changes in entity history, but exclude them from personal/team feeds, contribution totals, and attribution recency.

## Boundaries

- Depends on: `macro_event_broker`, `macro_event_topics`, `channel_sender`,
  `model-entity`, `model_owner`.
- `teammate_feed` (`src/outbound/pg_activity_repo/team_feed.sql`) reads other
  domains' tables to decide in SQL which teammate rows the viewer may see:
  `team_user`, `entity_access`, `comms_channel_participants`, `email_links`,
  `macro_user_links`, `email_threads`, and `call_entities`. It mirrors
  `EntityAccessService::get_users_by_entity`; change both together.
- Used by: most domain crates with activity surfaces (`documents`, `forms`,
  `databases`, `initiative`, `messages`, `channels`, `soup`, `call`, `chat`,
  `attention_feed`, `projects`, `github`, `email`, `properties`,
  `time_tracking`) and `ai_tools`.
  `ai_tools` reads `SubjectActivityPresence` so memory skips days without
  activity, and `UserActivity` over 14 days so it skips users who are away.
  `connection_gateway` writes seen times through `SeenLog`;
  `email_focus_worker` asks `UserActivity` over 7 days before working an
  inbox.

- CRM pipeline lifecycle and row changes write activity in their owning transaction; pipeline events participate in subject ranking. Only records owned by the pipeline's currently shared team receive content-free `edited` summaries; private or narrower-shared pipeline activity stays on the pipeline.
- Keep `call_linked` source call IDs in the pinned codec; the shared payload policy must authorize each source call before exposing the company/contact event, including after access revocation.
- Derive client entity-type fields from `ActivityWireRow`; its persisted `entity_type` is a string, and trusted GraphQL entity enums use the same lowercase wire values.
- `record_merged` is written by the CRM merge inside its own transaction (`insert_activities`), with only the values the team can see; GraphQL serves it as `GraphqlActivityRecordMerged` (the merged records' ids and names, and the dropped values), shown in a company's Activity section.

## Recipes

- Add a new activity source in a domain: implement `DomainActivity` for the
  domain's event type → map it in the domain crate's own consumer → register
  the topic in the hosting service's composition root. A new entity type stays
  out of the team feed until `team_feed.sql` gets a visibility case for it.
- Add a feed/timeline query: `src/domain/timeline.rs` or
  `src/domain/overview.rs` → `src/domain/ports.rs` → `src/outbound/pg_activity_repo.rs`.
- `domain/inspector.rs` reads one receipt-authorized CRM record, pipeline, document or task for local diagnostics; apply the shared payload filter and retain raw cursors even for empty visible pages.

## Checks

- `cargo test -p activity --features reads` (`SQLX_OFFLINE` unset); without
  `reads` the range tests in `domain/activity_range/test.rs` don't compile in.

- External chats have their own unread state and are excluded from activity ranking/Soup until that integration is added.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`

- Session and other activity reads preserve `agent_correlation_id` and nullable `agent_verb`; session visibility and existing entity/subject authorization still apply. The materializer restores both envelope fields before classifying an event.
- The session read is one scan of `activity_events_agent_session_idx`. A trigger stamps `agent_session_id` from the row's correlation on insert, so writers never set it; reads (`opened`) are left out of both the read and session delivery.
- Correlated rows publish a separate `SessionRecorded` activity-topic event even when no subject or entity viewer is addressable. The realtime consumer broadcasts those rows to session subscribers; the GraphQL adapter resolves correlation ownership through the existing agent correlation repository.
- The activity topic schema stays v2: a consumer drops frames of another version, so a bump would drop recorded frames between versions mid-deploy. Add a new event kind instead of reshaping one; an older consumer fails to decode the new kind and drops that frame only, after one receive backoff. `activity.purged` names its recipients and replaced the fleet-wide `activity.invalidated`, which consumers still read from older producers and turn into a refresh for everyone.
- A purge is announced only to the people who may still show its activity, read in the statement that deletes it (`pg_activity_repo/purge.sql`): each removed row's subject, with the purged ids of kinds that need no current-visibility check, and everyone sharing a team with one, with none. The entity's grants are gone by then, so its former audience can't be read. A purge is split into events of at most 2,000 ids (`MAX_PURGE_EVENT_IDS`), under the broker's message size limit. Subscribers get `Invalidated { entity_ids: Some(..) }` through a shared purge channel, apart from their bounded update queue, so a full queue never drops a purge; `None` means refresh everything (a lagged subscriber or an older producer's invalidation). A replayed purge removes nothing and announces to no one.

- `domain/visible_reads.rs` owns current project and CRM visibility for personal/team/range reads and overview references. Compose it with the primary-backed `outbound/entity_access_audience` adapter. Keep raw cursors when filtering denied rows; subscription adapters also recheck retained events before emission.
- `ActivityPayloadVisibility` is a feature-independent, object-safe port for current property and embedded-reference authorization on read-side records. The properties domain supplies `PropertiesActivityPayloadVisibility`; compose it at read boundaries before exposing payloads. Unknown and malformed actions are dropped rather than exposed.

- VisibleActivityReads filters personal and team feeds through `ActivityPayloadVisibility` with the human viewer; preserve raw page cursors when filtering rows.
