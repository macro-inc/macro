# soup_realtime_inbound

## What it is

Part of the Soup query feature (Home/Recent/Signal): the Kafka consumer that
maps document/project/chat/email/channel/property/call/pull-request and agent session lifecycle events to
`Patch::Updated`/`Patch::Deleted` and drives `soup_realtime_core`'s service.
It depends on every source domain's event types, which is why it is its own
crate: a mapping edit rebuilds only this crate and DSS.

## Start here

- `src/soup_consumer.rs` (feature `consumer`): independent Kafka listener for
  recipient-targeted patches in local GraphQL subscriptions.
- `src/kafka_consumer.rs`: `run_entity_update_consumer` (the loop DSS
  starts) and `process_event`, one `patches_from_<kind>_event` per source.

## Boundaries

- Depends on: `soup_realtime_core` and the source domains' event types
  (`call`, `channels`, `chat`, `documents`, `email`, `github_pull_requests`,
  `initiative`, `messages`, `projects`, `properties`, `system_properties`,
  `time_tracking`).
- Used by: `services/document_storage_service` only.

## Recipes

- Add a new source event: `src/kafka_consumer.rs` (map to `Patch`) →
  `soup_realtime_core`'s `../core/src/service.rs` if access expansion differs → its
  test in `src/kafka_consumer/test/`; add the domain crate to this
  `Cargo.toml`.

## Checks

- `cargo test -p soup_realtime_inbound`

## Gotchas

- An event's patches go out in batches of up to 500 (`NOTIFY_BATCH_SIZE`), one
  recipient lookup each, retried as a unit: a retry republishes the batch, and
  the event span records `entity_count`, `recipient_lookup_count`,
  `recipient_set_count` and `publish_count`.
- A source event's offset commits once every batch is published, or once a
  batch exhausts its five attempts: the rest of that event is then logged and
  dropped, so one event cannot wedge its partition. Shutdown mid-event leaves
  it uncommitted for redelivery, so downstream consumers must tolerate
  duplicate patches.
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
  channel that `crates/agents/bots` makes (it raises one with the name unchanged).
  An agent DM's membership repair (`crates/comms/channels` `ensure_agent_dm`)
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
  `SessionListRealtime` and `soup_realtime_outbound`'s `agent_sessions.rs`
  `SoupSessionListSignal`. Channel references and linked pull requests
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
