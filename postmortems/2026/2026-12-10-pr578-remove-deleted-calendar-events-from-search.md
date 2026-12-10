---
pr: 578
title: "fix(search): remove deleted calendar events from search index"
date: 2026-12-10
area: "search"
crates:
  - "calendar_events_core"
  - "calendar_events_outbound"
  - "calendar_service"
  - "email_service"
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/calendar/calendar_events/core/src/events.rs"
  - "crates/calendar/calendar_events/core/src/mutations.rs"
  - "crates/calendar/calendar_events/core/src/mutations/copy_writes.rs"
  - "crates/calendar/calendar_events/core/src/service.rs"
  - "crates/calendar/calendar_events/outbound/src/pg.rs"
  - "crates/clients/vendors/opensearch_client/src/calendar_event.rs"
  - "crates/clients/vendors/opensearch_client/src/calendar_event_repair.rs"
  - "crates/clients/vendors/opensearch_client/src/delete/calendar_event.rs"
  - "services/search_processing_service/src/domain/calendar_event_repair.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/calendar_event.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/process/calendar_event/link_delete.rs"
  - "services/search_processing_service/src/process/email/mailbox_delete.rs"
  - "services/search_processing_service/src/process/user.rs"
severity: user-facing
source: written
---

# fix(search): remove deleted calendar events from search index

[#578](https://github.com/macro-inc/macro-internal/pull/578).

## Symptom

Calendar events deleted through inbox disconnect, calendar disconnect, Google OAuth calendar scope loss, split recurring-series updates, or user profile deletion left their documents behind in the `calendar_events` OpenSearch index. Those stale documents were returned directly by `POST /search/simple` and consumed OpenSearch page slots before `POST /search` filtered missing rows during database enrichment.

## Root cause

Only single-event and provider-sync retirements published `CalendarTopicEvent::Deleted`. Bulk and cascade removal paths bypassed search index cleanup:

1. `LinkDeletionService::handle_delete` deleted `email_links`, cascading `calendar_events` via `ON DELETE CASCADE` without writing `calendar_change_log`, and `EmailTopicEvent::LinkDisconnected` only started `MailboxDeletes` on the `emails` index.
2. `disable_calendar_capability_tx` deleted all `calendar_events` on a link during calendar disconnect, Google OAuth scope loss, and the hourly capability sweep without publishing any broker event.
3. `CalendarMutationServiceImpl::update_copy` (`CalendarUpdateScope::All`) persisted Google's replacement event ID when updating a split (`_R...`) recurring series without retiring the replaced series source.
4. `process::user::remove_user_profile` deleted `documents`, `chats`, and `emails` for a removed user profile, omitting `calendar_events`.

## Fix

Added internal `CalendarTopicEvent::LinkDisconnected` and published it after commit from `disconnect_calendar`, `apply_google_grant` (when calendar capability transitions off), and `disable_without_capability_once`. Wired throttled background `_delete_by_query` tasks (`CalendarLinkDeletes`, fenced against same-link reconnects by excluding live primary `calendar_events.id` rows and running a coalesced follow-up pass when a reconnectable link disconnects again while followed or adopts an existing cross-pod task) onto both `CalendarTopicEvent::LinkDisconnected` and `EmailTopicEvent::LinkDisconnected`. Updated `update_copy` (`CalendarUpdateScope::All`) to retire replaced split-series sources, added `delete_calendar_events_by_owner_id` to `remove_user_profile`, and added `POST /internal/backfill/deleted-calendar-events` (`dry_run: true` by default) to clean up historical orphaned index documents.

## How it was found

A read-only reverse audit comparing backfilled `calendar_events_v1` OpenSearch documents against `calendar_events` in Postgres found 9,500 of 9,746 deleted events still present in the search index, with 890 of 1,044 sampled missing rows lacking `calendar_change_log` delete entries (matching `email_links` cascade deletes) and 154 having `delete_event` entries (matching `disable_calendar_capability_tx` and pre-enablement deletes).

## Prevention

Added unit and database integration tests covering `CalendarTopicEvent::LinkDisconnected` emission across `disconnect_calendar`, `apply_google_grant`, and `disable_without_capability_once`; split-series retirement on `update_copy` (`CalendarUpdateScope::All`); `EmailTopicEvent::LinkDisconnected` triggering both email and calendar background deletes; reconnect live-event exclusion, same-link follow-up passes, and cross-pod task adoption in `CalendarLinkDeleteTasks` / `MailboxDeletes`; `remove_user_profile` deleting `calendar_events`; and `DeletedCalendarEventRepair` dry-run and primary-confirmed orphan deletion.

## Prior art

- [#11267](https://github.com/macro-inc/macro/pull/11267) (`postmortems/2026/2026-11-18-pr11267-let-the-projection-relay-alone-publish-an-outlook.md`): Outlook projection changes publish via a Postgres outbox trigger, whereas Google event removals rely on application-layer publication.
- [#11262](https://github.com/macro-inc/macro/pull/11262): Disconnecting an inbox (`email.link_disconnected`) reclaims `emails` documents via a throttled background `_delete_by_query` task (`MailboxDeletes`), which this fix extends to `calendar_events`.
- [#11328](https://github.com/macro-inc/macro/pull/11328) (`postmortems/2026/2026-11-18-pr11328-turn-off-google-calendars-that-can-no-longer-sync.md`): Introduced `disable_calendar_capability_tx` to purge local Google calendar copies without per-event Kafka fanout.
- [#9417](https://github.com/macro-inc/macro/pull/9417) (`postmortems/2026/2026-11-03-pr9417-stop-a-deleted-split-google-series-from-coming.md`): Retired replaced split Google recurring series sources during `delete_copy`, which `update_copy` (`CalendarUpdateScope::All`) still missed.
- [#11488](https://github.com/macro-inc/macro/pull/11488) (`postmortems/2026/2026-11-19-pr11488-remove-deleted-chat-messages-that-stay-searchable.md`): Established the paged replica-then-primary index-vs-Postgres orphan repair job (`dry_run: true` default) mirrored by `deleted-calendar-events`.
