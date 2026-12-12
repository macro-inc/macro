# soup_realtime

Keeps cached Soup results (Home, Recent, Signal) live: turns entity Kafka events
into recipient-targeted Soup patches on `macro.soup`
(`inbound/src/kafka_consumer.rs`, `core/src/service.rs`) and fans them out to
instance-local, user-keyed subscriptions (`outbound/src/soup_consumer.rs`). No
composition root; tasks run only on a caller's `TaskTracker`. Query logic is `soup`; what is filterable per
entity is `soup_filter_projection`. See [README.md](README.md). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p soup_realtime_core -p soup_realtime_inbound -p soup_realtime_outbound` (`SQLX_OFFLINE` unset); new source events get a
  test in `inbound/src/kafka_consumer/test/`.

## Gotchas

- See [README.md](README.md) for task-neighbor fanout and canonical reciprocal events. Skip neighbor lookup for explicit `is_task:false` updates; older publishers retain indexed fallback. Hydrate neighbor batches within one 250 ms deadline without retries, publishing direct patches on failure.

- Patches publish in batches of up to 500 (`NOTIFY_BATCH_SIZE`), retried as a
  unit. An event's offset commits when every batch is published or one fails
  five times (the rest is logged and dropped); shutdown mid-event redelivers,
  so consumers must tolerate duplicate patches.
- Recipients come from current access, so a hard-deleted entity reaches no one
  by lookup. Events that remove access name the users who lost it
  (`participant_user_ids`, `lost_access`), patched through
  `SoupRealtimePatch::with_named_recipients` / `only_for_former_accessors`.
- The audience lookup answers channels from a roster cache up to 10 s old, so
  membership events read the roster uncached
  (`UserAccessExpander::current_accessors`).
- A removed channel member gets `Updated` for team or public channels and
  `Deleted` for private channels and DMs.
- Property definition and option lifecycle events are ignored: they don't name
  every affected entity. Channel threads use their channel as access source.
- Only `agent_session.opened` and `.deleted` patch sessions here; list-field
  changes come from the harness through `SessionListRealtime` and
  `SoupSessionListSignal`.
- CRM records patch here for custom properties only; built-in field edits,
  archive and restore come from the CRM service through `RecordChanges` and
  `SoupCrmRecordChanges`. An archive reads its records' viewers before it
  writes, since afterwards plain members are no longer found to send them
  `Deleted`. A company's archive, restore or visibility change tells its
  Team people in batches, as the company's viewers; private people go to
  their owner.
- Every `macro.time_entries` event refreshes its task's document row: the only
  way a Time logged total reaches other viewers live.
- Call attendance patches go only to the viewer whose attendance changed; call
  deletion goes to prior viewers because current grants are gone.
