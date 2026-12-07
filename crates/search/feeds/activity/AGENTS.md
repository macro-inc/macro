# activity

One `activity_events` row per "a principal did something to an entity", plus
`user_last_seen`. Domain crates decide what counts as activity and depend on
this crate with `default-features = false` (models only); the hosting service
declares topics and dispatches. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p activity_core -p activity_inbound -p activity_outbound --features reads`; without `reads` the
  `core/src/activity_range/test.rs` tests don't compile in.

## Gotchas

- `team_feed.sql` decides in SQL which teammate rows a viewer may see, from
  other domains' tables (`team_user`, `entity_access`, channel participants,
  email links and threads, `call_entities`, and for CRM rows `crm_companies`,
  `crm_contacts` and their `crm_*_aliases` by the team rule of
  `get_crm_company_access`/`get_crm_contact_access`). It mirrors
  `EntityAccessService::get_users_by_entity`; change both together. A new
  entity type stays out of the team feed until `team_feed.sql` has a case.
- `UserActivity::is_active` repeats `idx_activity_events_own`'s predicate;
  change both together. Active means seen (a signed-in client) or acted by the
  user; views, appearance changes, code-mode runs and agent work don't count.
- Commit appearance history with `AppearanceUpdate` and
  `pg_activity_repo::insert_activities` in the entity transaction; broker
  events must not insert duplicates. Keep appearance changes out of feeds,
  totals and attribution recency.
- Writers never set `agent_session_id` (a trigger stamps it); reads keep
  `agent_correlation_id` and nullable `agent_verb`. Correlated rows also
  publish `SessionRecorded`.
- The activity topic schema stays v2: add an event kind instead of reshaping
  one, since consumers drop frames of another version.
- Purges are announced only to people who may still show the activity, read in
  the deleting statement (`purge.sql`), split at `MAX_PURGE_EVENT_IDS`, through
  a channel apart from the bounded update queue.
- `core/src/visible_reads.rs` owns project, CRM and property-definition read
  visibility; compose it with primary-backed entity and property access. Filter
  whole private property events, including malformed ones, and keep raw cursors.
  A CRM row under a merged-away record's old id is checked as the record it went
  into (`visible_crm_history`).
  CRM entity previews authorize the current parent before expanding its retired
  ids, then sort and limit the combined history once; preserve stored row ids.
- External chats are excluded from activity ranking and Soup.
- `ActivityTimeline::read_ids` hydrates at most 200 ids, keeping entity scope and the owner's activity selection.
- `ActivityReceipt` carries optional timeline sequences; the materializer forwards them to publishers only after storage commits.

Docs: `docs/architecture/agent-activity-correlation.md`.
