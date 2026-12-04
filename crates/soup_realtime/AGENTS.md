# soup_realtime

## What it is

Part of the Soup query feature (Home/Recent/Signal) — keeps cached Soup
results live by turning document/project/chat/email/channel/property/call/agent
session Kafka events into recipient-targeted Soup patches, and fanning those out to
instance-local, user-keyed subscriptions. No composition root; starts no
tasks itself.

## Start here

- `src/domain/service.rs`: resolves the current accessors of a batch of patches
  in one access lookup (plus an uncached accessor read per entity a removal
  names former accessors of), keeps those who can see an entity again out of
  its former accessors' patch, and publishes one `Patch` per recipient to
  `macro.soup`.
- `src/domain/models.rs` + `src/domain/ports.rs`: the `Patch<Entity>` shape
  and the ports the service depends on.
- `src/inbound/kafka_consumer.rs`: maps each source Kafka event to
  `Patch::Updated`/`Patch::Deleted` (`consumer` feature).
- `src/outbound/soup_consumer.rs`: `SoupRealtimeConsumerService`, consuming
  recipient-targeted patches into per-user subscriptions.
- `src/outbound/kafka_publisher.rs`, `entity_access.rs`, `agent_sessions.rs`:
  the Kafka and access-expansion adapters; `entity_access.rs` makes one
  `EntityAudienceLookup` call per entity type in a batch.
- `src/inbound/kafka_consumer/task_dependencies.rs` + `src/outbound/task_dependency_neighbors.rs`: task status and lifecycle fanout, 500-ID neighbor batches, and each neighbor's own access source. Current relationship writers publish reciprocal events; only legacy relationship events expand again.

## Scope

- Owns: event → recipient-targeted Soup patch mapping, and local fan-out of
  those patches to subscribers.
- Not here: the Soup query/filter logic itself → `soup`; deciding what's
  filterable/cacheable per entity → `soup_filter_projection`.

## Boundaries

- Depends on: `macro_event_broker`, `macro_event_topics`, `model-entity`,
  `model_owner`; feature-gated: `channels`, `chat`, `documents`, `email`,
  `call`, `github_pull_requests`, `initiative`, `properties`, `projects`,
  `system_properties`, `time_tracking`, `rdkafka` (`consumer`),
  `entity_access` (`outbound`), `agent_session` (both).
- Used by: `complete_graph`, `graphql_soup`, `attention_feed`.

## Recipes

- Add a new source event: `src/inbound/kafka_consumer.rs` (map to `Patch`) →
  `src/domain/service.rs` if access expansion differs → its test in
  `src/inbound/kafka_consumer/test/`.

## Checks

- `cargo test -p soup_realtime` (`SQLX_OFFLINE` unset).

## Gotchas

- An event's patches go out in batches of up to 500 (`NOTIFY_BATCH_SIZE`), one
  recipient lookup each, retried as a unit: a retry republishes the batch, and
  the event span records `entity_count`, `recipient_lookup_count`,
  `recipient_set_count` and `publish_count`.
- A source event's offset commits once every batch is published, or once a
  batch exhausts its five attempts: the rest of that event is then logged and
  dropped, so one event cannot wedge its partition. Shutdown mid-event leaves
  it uncommitted for redelivery, so downstream consumers must tolerate
  duplicate patches. The Soup-topic receiver (`SoupRealtimeConsumerService::run`)
  instead returns after five failed receives for its supervisor to restart.
- Skip dependency lookup for Document Updated events marked `is_task:false`; old publishers retain an indexed task-root lookup. Keep the original document patch, add only neighbors, and preserve deletion/property fanout and existing restoration handling.
- Hydrate all dependency neighbor batches within one 250 ms deadline without retries; publish direct patches when hydration fails or expires.
- Property definition/option lifecycle events are intentionally ignored; they
  don't identify every affected entity.
- Channel threads use their containing channel as the access source.
- Archive imports publish the channel for its current uncached roster through
  the same recipient-targeted Soup stream.
- Recipients come from current access when the event is processed, so an
  entity hard-deleted before then reaches no one by lookup. `channel.deleted`
  names the members it had (`participant_user_ids`), and its `Deleted` patch
  goes to them as well (`SoupRealtimePatch::with_named_recipients`); events
  from before that field reach only current accessors.
- `initiative.updated` and `document.updated` name the users a member
  removal, sharing change or document folder move left out (`lost_access`, read by the producing
  service before and after its write), and they get a `Deleted` patch
  (`SoupRealtimePatch::only_for_former_accessors`). The entity's accessors are
  read when it is delivered, uncached (`current_accessors`, once per entity in
  a batch, and the batch's update for it uses the same read), so one given
  access back before then hears only the update. Events from before that field
  name no one.
- The audience lookup answers channels from entity access's roster cache,
  up to ten seconds old, so a membership event is not routed by it alone.
  `channel.participant_added` names the added users as recipients.
  `channel.participant_removed` updates the channel for its remaining members
  and sends the removed members their own patch
  (`SoupRealtimePatch::only_for_former_accessors`): `Updated` for a team or
  public channel, which they can still open unjoined, `Deleted` for a private
  channel or DM. That patch has the channel's roster read now, uncached
  (`UserAccessExpander::current_accessors`), once per channel in a
  batch, and the members' update uses the same read: a removed member added
  back before the event is consumed gets only the members' update. Channel
  side effects publish from separate tasks, so a re-add can be published
  before the removal it follows; the removal's roster read still sees the
  rejoin. Every channel settings patch raises `channel.updated`, so conversions and
  auto-join changes reach members too, and so does a change of the bots in a
  channel that `crates/bots` makes (it raises one with the name unchanged).
  An agent DM's membership repair (`crates/channels` `ensure_agent_dm`)
  raises nothing: no writer marks a direct agent DM row left except deleting
  its bot, after which the DM cannot be reopened.
- Agent sessions enter and leave lists from `macro.agent_session_lifecycle`:
  `agent_session.opened` (a fresh session, or a warm one claimed) updates the
  session for its current accessors and names its owner and audience, since
  the lookup can lag a session just created; `agent_session.deleted` deletes
  it for its owner and audience only (`SoupRealtimePatch::only_for`), as its
  grants are gone. Every other lifecycle event patches nothing: list-field
  changes (turn state, rename, archive, pull request, branch, task) reach
  every session's viewers from the harness, through `agent_session`'s
  `SessionListRealtime` and `outbound/agent_sessions.rs`'
  `SoupWorkRegistrationSignal`. Channel references and linked pull requests
  patch sessions too.
- Every `macro.time_entries` event refreshes its task's document row, which
  carries the new Time logged property; the event itself is not a property
  event, so this is the only way a total reaches other viewers live.
- Call starts, archives, record edits and imports patch the
  viewer's current row. Attendance patches go only to the viewer whose
  attendance changed. Edits revisit prior viewers when a grant may have
  changed, and deletion goes to prior viewers because current grants are gone.
  Summary and recording-ready events leave list membership alone. Unmaintained
  call lists still reconcile when a call patch arrives.

## Related

- `README.md`: concise architecture and delivery overview.
