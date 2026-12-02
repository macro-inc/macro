# calendar_events

Role model for `pattern-queues`; keep it exemplary, change the skill when you change the shape.

## What it is

Part of Calendar: owns the stable `CalendarEvent` entity — parsing from
external sources (Google Calendar, Outlook, email invitations), mutation,
reminder dispatch, team availability, and provider/Postgres persistence.

## Start here

- `src/domain/models.rs` + `src/domain/events.rs`: the `CalendarEvent` entity and
  recurrence-occurrence projections.
- `src/domain/mutations.rs`, `src/domain/invitations.rs`, `src/domain/meeting_links.rs`:
  write paths — mutations, email invitations, and Macro-call meeting links.
- `src/domain/capabilities.rs`: Google's organizer-set `GuestPolicy` and the
  `ViewerCapabilities` every read surface exposes as `viewerCan`.
- `src/domain/team_availability.rs` + `src/domain/team.rs`: team sharing/availability.
- `src/outbound/google.rs`, `src/outbound/pg.rs`: Google Calendar and Postgres adapters.
  The Google one takes its base from `GoogleCalendarApiUrl`
  (`OVERRIDE_GOOGLE_CALENDAR_API_URL`).
- `src/outbound/pg/outlook.rs`: durable Outlook synchronization; preserve
  provider-specific coverage on discovery.
- `src/outbound/gateway_refresh.rs` (feature `gateway-refresh`): the one
  `CalendarRefreshNotifier` and `CalendarTeamNotifier` every host composes
  (`calendar_service`, `email_service`, `document_storage_service`). A
  change to an inbox's calendars is one gateway request to its owner and
  delegates, found by `link_id` alone, plus their teammates with
  `with_team_refresh` (only `calendar_service`, with team sharing on). It
  sends from the host's `event_broker_tracker`, so shutdown drains it; a
  host awaits `refresh_inbox_viewers` itself only from its own tracked work.
- `src/inbound/dispatch_worker.rs` + `src/outbound/sqs_dispatch_queue.rs`: reminder
  dispatch queue (feature `dispatch`/`dispatch-sqs`).

## Scope

- Owns: the `CalendarEvent` entity, its Google/Outlook/email sources, recurrence
  occurrences, reminder dispatch, and team calendar sharing/availability.
- Not here: booking links, scheduling pages, and host/attendee booking policy →
  `crates/calendar_scheduling`; the calendar service's HTTP composition root →
  `services/calendar_service`.

## Boundaries

- Depends on: `call` (feature `call-meetings`, meeting links), `macro_user_id`,
  `notification` (feature `notify`), `model_notifications`, `aws-sdk-sqs`
  (feature `dispatch-sqs`), `connection_gateway_client` (feature
  `gateway-refresh`).
- Used by: `email`, `ai_tools`, `channel_bots`, `graphql_calendar`, `complete_graph`,
  `calendar_scheduling`, `search_service`.

## Recipes

- Add a mutation: `src/domain/mutations.rs` → `src/outbound/pg.rs` (or
  `src/outbound/calendar_service_mutations.rs` for the HTTP client adapter) →
  `src/inbound/mutation_router.rs` / `src/inbound/toolset.rs`.
- Add a reminder type: `src/domain/reminder_dispatch.rs` → `src/inbound/dispatch_worker.rs`
  → `src/outbound/notification_notifier.rs`.
- Change team availability: `src/domain/team_availability.rs` → `src/outbound/pg_team.rs`
  → `src/inbound/team_router.rs` / `src/inbound/team_toolset.rs`.

## Checks

- `cargo test -p calendar_events` (`SQLX_OFFLINE` unset).
- `cargo test -p gmail_emulator calendar` runs the Google adapter against
  the emulator's Calendar API; extend it when the adapter calls Google in a
  new way.

## Gotchas

- `CalendarEvent` is the stable Macro entity; external calendars and email
  invitations are sources feeding it, and recurrence instances are queryable
  occurrence projections, not separate events — don't model them as new entities.
- Imported point (non-recurring) events must survive sync and cache round-trips
  unchanged (#7762) — a regression here silently drops user events.
- Occurrence reads (`list_occurrences`, team out-of-office) reject a window
  outside the materialized range (now − 365 to now + 730 days). The streamed
  sync plans its calendar windows a day inside
  `OccurrenceRange::historical_sync`, which the document storage service
  passes to `soup_sync_stream`, so its pages stay inside the range when they
  run later; change the range there.
- Normalize imported Google all-day events with matching start/end dates to one
  day in the adapter, including recurring instances and overrides; preserve the
  raw provider payload and keep reversed dates invalid.
- Only an organizer (or a guest the organizer lets modify) may replace an
  event's attendee list. Everyone else adds guests through `invite_guests`
  (`src/domain/mutations/invite.rs`); a guest's `update_event` attendees are
  routed there and removals are refused. Google refuses new attendees in
  `attendeesOmitted` mode (`omittedAttendeesSpecified`), so the invite writes
  the whole list Google returned plus the new guests, and a guest is refused
  (`guest_list_hidden`) while the organizer hides the guest list, since their
  copy lacks the guests it would drop. Microsoft Graph has no attendee-side
  write either: an Outlook organizer adds guests with the same full-list write
  (`email_api_client`'s `outlook/calendar/invite.rs`), and an Outlook guest may
  only answer (`guests_cannot_invite`). An Outlook organizer may not answer:
  Graph fixes the organizer's response, so `ViewerCapabilities::rsvp` is false
  and the adapter refuses an answer with `NotAttendee`.
- A guest without `edit_details` may change only what Google keeps on each
  guest's copy (reminders, availability) and add guests where allowed:
  `update_event` drops details the patch repeats at their stored value
  (`get_event_details`, the series or the addressed occurrence) and refuses
  any other detail change with `GuestsCannotModify` before inviting anyone.
  Someone neither organizing nor invited is left to their calendar access.
- Only the organizer of a Google copy sets the guest policy
  (`src/domain/mutations/guest_policy.rs`): drafts and patches carry it as
  Google's three switches, a policy equal to the stored one (or Google's
  defaults on create) is dropped, a change from anyone else is `NotOrganizer`,
  one on Outlook, which has no such switches, is `ProviderRejected`, and one
  scoped to a single occurrence or on a new out-of-office event is
  `InvalidInput`.
  `ViewerCapabilities::set_guest_policy` is therefore Google-only, and
  `organize` is the organizer signal clients read instead.
- The organizer's own copy decides the guest policy of every Macro-held copy
  of a Google meeting (`src/outbound/pg/guest_policy.rs`). Google takes 4 to
  12 seconds to carry an organizer's change to its guests' copies, and a guest
  invite in that window gets a 200 while Google drops the guest and mails
  nobody. The organizer's copy is the Google source on the calendar Google
  names as the organizer (the address for a primary calendar, the calendar id
  for a secondary one) that its inbox can write: the copy
  `organizer_copy_calendar_id` routes organizer writes through. Every upsert
  reads that source's policy and writes it to each entity of the meeting with
  that organizer (the organizer's own, when its canonical copy is the
  primary-calendar invitation, included) and to every other Google source's
  projection, across users, so a guest-side write or an invitation read-back
  echoing Google's stale switches cannot reopen inviting. Copies pair by
  `calendar_meeting_uid` and organizer; Outlook copies and snapshots take no
  part. The aligned copies' inboxes get change-log entries and refresh nudges
  (`CalendarEventWriteOutcome::aligned_copies`). An organizer whose calendar
  no Macro inbox writes still reaches guests only through Google's sync.
- Sharing an event into a channel writes an `entity_access` row on the
  sharer's copy. The `calendar_event_entity_access_cleanup` trigger deletes it
  with the event row, which covers every way a copy goes away: a delete
  through Macro, a sync tombstone or removal, a disabled calendar, and the
  `email_links` cascade when the inbox is removed. A cancelled, private or
  confidential row keeps its grants, since readers skip them and the row can
  come back. Removing one source, or cancelling one occurrence, leaves the row.
- A channel-shared event reaches a member's calendar as a snapshot, not a
  seat: `copy_shared_event` (`src/domain/mutations/copy.rs`) imports it under
  the meeting's iCalendar UID with no join link, behind the same
  `event_export` visibility query as the .ics route. Google imports only for
  the organizer or an attendee (`participantIsNeitherOrganizerNorAttendee`,
  mapped to `copy_refused`), so the body keeps the real organizer and lists
  the target calendar, accepted, as the only guest, plus the private
  `macroSnapshot` extended property. Sync stores it as `is_snapshot`, which
  grants no capability and makes RSVPs and invites fail with `snapshot`,
  since neither would reach the meeting. An invitation to the same meeting
  later lands on the snapshot's Google event (same UID, marker kept), so
  `import::is_snapshot` counts a marked copy as a snapshot only while it holds
  what the import wrote: the calendar as its only attendee, answered. Another
  attendee (a Google meeting with guests lists its organizer) or the
  calendar's row back at `needsAction` makes it the owner's seat, and the
  Postgres upsert keeps a source stored as a seat from turning back after
  they answer. Its owner changes its details only
  as a guest without modify rights would (reminders and availability), and
  may delete it. The mutation target reads the flag from the addressed
  copy's projection, since a snapshot can share its entity with the real
  meeting on another calendar of the same inbox. Google
  only: never import over a UID the calendar already holds, since an import
  updates that event in place and would strip an unsynced invitation's
  guests. The agent adds a copy with `AddSharedCalendarEvent`
  (`src/inbound/toolset/add_shared_calendar_event.rs`) only while the
  `ENABLE_CALENDAR_ADD_SHARED_EVENT` deployment switch is on (off unless set,
  like the card's `enable-calendar-add-shared-event`); without a `calendarId`
  it takes the card's only target calendar or asks which one. An event file
  forwarded by email takes the same import through
  `CalendarSnapshotImporter::import_snapshot`, fed an `EventSnapshot` that
  `crates/email`'s `invitation_import` builds from the email's saved snapshot.
  Only the channel-share path strips the Macro call
  (`content_without_macro_call`, behind `EventSnapshot::without_macro_call`);
  a forwarded file keeps the join link it carries.
  The other direction, a guest forwarding their copy of an event, renders it
  through `CalendarEventForwardSource::event_forward`, which also names the
  inbox holding that copy (`meeting_copies`), and is `None` for a channel
  share or a delegated inbox's copy; `crates/email`'s `event_forward` sends
  it. The copy decides the kind (`ForwardedCopy::outside_organizer`, read by
  `forwarded_copy` from every source of the copy): Google's private copy
  (`privateCopy` in the stored raw payload, which Google sets on every
  invitation from another calendar system) that is not a snapshot, whose UID
  Google did not mint (`…@google.com`), and that names its organizer becomes a
  `METHOD:REQUEST` invitation naming only the recipients, answered to that
  organizer, as Google's own Add guests sends there. Anything else, a Google
  organizer who turned inviting off above all, keeps the `METHOD:PUBLISH`
  file naming no attendees, so a recipient can only add it to their calendar
  and nothing reaches the organizer; missing evidence falls back to it. One
  renderer serves every use: `render_event_ics` takes an `IcsPurpose`, and
  only `Forward` keeps the Macro call and adds the copy's conference link
  (`JoinLink`), which `Share` (the .ics download) and channel shares never
  carry.
- Asking to join a channel-shared event (`src/domain/join_requests.rs`) is a
  Macro-stored request, not an `entity_access` row: the grant is a provider guest
  write. Eligibility is the invite path's own `copy_capabilities` on the
  sharer's copy, so a request that can be made is one the sharer can accept,
  and accepting calls `invite_guests` as the sharer
  (`src/domain/mutations/join.rs`). A declined request stands: asking again
  is refused with `Declined` (409 `request_declined`) and never notifies the
  sharer twice. While the requester's request is pending or accepted,
  `copy_shared_event` refuses with `JoinRequestOpen`: the answer is an
  invitation under the meeting's UID, which a snapshot imported meanwhile
  would take in. A declined requester may still add a copy. Nothing in the
  domain retires the sharer's notification: opening the event marks it seen,
  a trigger on `calendar_event_join_requests` running
  `delete_answered_join_request_notification` deletes it when anyone answers
  the request, a second there running
  `delete_removed_join_request_notification` deletes it with the request row,
  which the requester's account deletion cascades away, and two triggers on
  `calendar_events` running `delete_calendar_event_join_request_notifications`
  delete it with the event row, or when the row turns `cancelled` (Outlook can
  keep a cancelled meeting). That covers the ways a copy goes away listed for
  channel grants above, and each delete reaches open clients through
  `trg_notify_user_notification_deletes`. An event can hold several open
  requests, so the triggers on the request row match the `requestId` in the
  notification's metadata, not the event alone. The notifier only queues, so a
  backlog can deliver a notification after that cleanup; a `notification`
  insert trigger skips it while the event is gone or cancelled or the request
  is no longer pending, locking the event and then the request to decide in
  order with a change in flight. Deleting an event reaches both delete cleanups
  in one transaction, and whichever runs first leaves nothing for the other.
  Both lock only `notification` rows, once the delete holds its row, so neither
  changes that order. The cancelled row keeps its requests, as it keeps its
  grants, and a cancelled occurrence changes neither.
  An answer that changes the request reaches open clients through
  `CalendarRefreshNotifier`, after it is stored (the nudge for an acceptance's
  invite can go out before that, too early to carry it): `calendar_changed` for the owner and
  delegates of the sharer's inbox, whose `refresh_calendar` refetches open
  request lists, and `join_request_answered` for the requester, who views the
  event through the share, so that signal names the event and never the
  sharer's inbox. A list reader may hold no notification, so the delete above
  is not that signal. An answer to a request no longer pending returns it
  unchanged and stays quiet; the client reads a status other than its decision
  as already answered. Only an acceptance whose invitation is being written
  overrules a decline (`resolve_join_request`), and it returns `accepted`.
  A new request reaches open lists the same way: `request_to_join` sends
  `calendar_changed` for the inbox of the sharer's copy once the row is stored,
  and only when this ask created it, so a repeat or a refused ask stays quiet.
  Each inbox holds its own entity, so however many of its calendars hold the
  event there is one list and one nudge, and another inbox's copy has its own
  list. The signal names that inbox, so it goes only to the list's readers;
  the requester is never one, since a reader's own view of the event is
  `OwnCopy`, which refuses the ask. The web also refetches the list when the
  sharer's notification lands, but that is not the signal: it reaches no
  delegate, a muted category never sends it, and the notifier only queues.
  `document_storage_service` hosts the ask, so it composes the gateway
  refresh adapter too.
- `update_event_with_macro_call` (`src/domain/meeting_links.rs`) switches an
  existing event to a Macro call in one provider write, so attendees get one
  update: it reads the stored content through `CalendarEventDetailsReader`,
  mints the call, appends the join line and removes the provider conference.
  Only the calendar service composes it (`macroCall` on `PATCH /events/{id}`);
  the agent tool forwards through `CalendarMacroCallService`. A retry finds the
  link already written and mints nothing. Outlook cannot drop a Teams meeting
  from an event, so that call is refused and the fresh meeting cancelled. The
  web editor still attaches a call in two writes (`use-event-editor.ts`).
- Calendar mentions reach the agent as document mentions (`blockName`
  `calendar`), but `ReadContent` and `ReadMetadata` need document access, which
  a channel-shared event never grants. The agent reads a mentioned event with
  `ReadCalendarEvent` (`src/inbound/toolset/read_calendar_event.rs`), which goes
  through `mention_previews`: the hover card's visibility and fields. A preview
  that falls back to a channel share loses its Macro call there, in the
  repository and before the description cap, since the join line closes the
  description. Whoever resolves to their own copy keeps it: the card's Join
  button reads the link from the preview. Only the generated Macro call goes;
  join text a provider wrote into the body, as a Teams invitation's, stays, as
  it does in a snapshot. Search rows apply the same rule, but a row stays on
  the hit instead of resolving to the viewer's copy, so there a snapshot does
  not count as holding the meeting.
- `ListCalendarEvents` and `ReadCalendarEvent` return `startLocal` and `endLocal`,
  the times spelled out with their weekdays in the user's time zone
  (`local_time_fields`), because models misname the weekday of an ISO date.
- A person's time zone has one answer: `CalendarOccurrenceService::time_zone`,
  the default they set (`calendar_time_zone_preferences`, `GET`/`PUT
  /time-zone` on the calendar service, the SDK's `calendar.setTimeZone`),
  else their primary calendar's zone, else none
  (`domain::time_zone::TimeZoneFacts::resolve`). Agents' current time, channel
  bots, routine runs, these tools, Focus and anything new that asks for "the
  person's zone" read it there; never read `calendars.time_zone` for that.
  `time_zone_facts` reads both in one statement and `resolve` alone picks,
  so a stored name the tz database stops knowing counts as unset. `PUT` with
  `timeZone: null` forgets the stored zone (`TimeZoneUpdate::Clear`); a
  missing key keeps it. The stored zone is Macro's own: nothing writes it to
  Google or Outlook, and a primary calendar's zone change stops mattering
  once the person picks one. The row's `ask_to_update` is their switch for
  the web's prompt when the device's zone differs.
- Google names the calendar an event was made on as its organizer, so an
  event on a secondary calendar has that calendar's id
  (`…@group.calendar.google.com`) as `organizer_email`; Google's
  `organizer.self` is not stored. An inbox organizes an event when the
  organizer is its address or a calendar it can write
  (`OwnedInbox::organizes`, fed by `owned_inboxes`' `writable_calendar_ids`),
  as Google allows, and the mention preview's `inbox_organizes` and
  `meeting_copies` apply the same rule in SQL. Search's organizer `me`
  (`type:meeting from:me`) is narrower, since it names a person and not an
  inbox: `CalendarEventLabelReader::own_organizers` returns `OwnOrganizers`,
  the requester's own inbox addresses and the Google group calendars
  (`OwnedInbox::group_calendars`) those inboxes write, and search counts an
  event on one of those calendars only when its `creator_email` is one of
  the addresses. A colleague's primary calendar shared with edit rights has
  the colleague's address as its id and is never the requester's.
  When such an event also lists
  the inbox's address, Google invites its primary calendar too, and both
  copies share one entity whose canonical copy is that invitation. Changes
  only the organizer may make (details, guests, guest policy, deleting) go
  through the copy on the organizer's calendar
  (`CalendarEventMutationTarget::organizer_copy_calendar_id`,
  `src/domain/mutations/organizer_copy.rs`), then the addressed copy is read
  back (`CalendarMutationProvider::refresh_event`); reminders, availability
  and answers stay on the addressed copy, written before the organizer's
  copy. Google carries the change to the invitation 15 to 30 seconds later,
  so the read-back is usually stale: the response takes the meeting from the
  organizer copy's echo, and the Postgres upsert lets a user edit through the
  organizer's copy write the meeting's title, description, location and
  visibility (stamped in `calendar_events.content_updated_at`) and its whole
  schedule, guests included. The canonical copy retakes that content only
  once it is at least as fresh, and until then `fetch_source_contents` serves
  every older copy with it, since the web shows a copy's own title. Only a
  user edit starts this; a sync of the organizer's copy leaves content to the
  canonical copy as before. A new event lists the inbox as an accepted guest
  on its primary calendar and on Outlook, but on another Google calendar only
  when it has other guests, as Google's own client does, so a solo event is
  one block.
- `viewer_can` is viewer-relative, like an attendee's `is_self`: resolve it with
  `ActorInboxes::mark_event` and the copy's source link wherever a read path
  marks the viewer, and never store it. Calendar caches refresh only the
  events the change log lists, so a change to how capabilities are resolved
  leaves cached events with the old ones until each changes; ship it with a
  migration that logs an upsert for every event it affects, as
  `20261026184741_log_events_organized_by_a_writable_calendar.sql` does for
  events a writable calendar organizes. Migrations run before services roll,
  so a cache that refetches while an older instance answers takes the old
  read and moves past the entry: merge that migration only after the release
  carrying the read is live in production, or log once more then, as
  `20261201001618_log_subscription_calendars_after_release.sql` does for
  calendars added by URL or subscribed from the web. Each connected inbox gets its own copy
  (entity) of an event, written through that inbox's grant, so the viewer
  organizes or attends a copy only as its inbox: another of their inboxes on the
  same event lends it nothing, and only that inbox's row is `is_self`. Mutations
  act as `CalendarEventMutationTarget::copy_inbox`, and so does an RSVP without
  a `responding_email`. A delegate owns no copy inbox and gets nothing beyond
  the no-attendees rule. `guest_policy` is stored on the entity row (the
  canonical copy's values) and in each source's projection, omitted there while
  it holds Google's default. Event responses always carry both;
  `StoredSourceProjection` strips them so unchanged events keep comparing equal.
  Since one meeting on two inboxes is two entities, the agent tools label every
  event they return with its calendar's name, its `inbox` and the user's
  `myRole` there (`ToolEventRole::of`), so the agent can ask or pick by inbox.
  Their descriptions set the rule: reminders and an answer may go to one copy
  if the reply names its inbox (an answer asks first when the user is a guest
  through several inboxes); a change whose effect differs by copy (details,
  guests, permissions, deleting) goes to the only copy allowed to make it, with
  the reason, or the agent asks, and guests are added from the copy the user
  organizes. The agent must never choose between the user's inboxes itself,
  whatever they look like: the SDK's CalendarNamespace overview, the delete
  and update docs and the DeleteCalendarEvent and UpdateCalendarEvent
  descriptions state the ask rule first. `domain::copies::check_copy` enforces it: such a change on a meeting
  the user holds through several of their own inboxes (`meeting_copies`) is
  refused, listing each copy and ending with the question to ask word for
  word, until `inbox` names the addressed copy's inbox. The route cannot tell
  an inbox the user chose from one the agent picked, so the wording is the
  only guard against a guess. UpdateCalendarEvent and DeleteCalendarEvent check
  every call; the update, invite-guests and delete routes check every program
  run (`macro_authorization::is_program_run`: a token signed for an agent or a
  routine, owner routine steps included, or a request carrying
  `x-macro-code-execution`, which `code_execution`'s bootstrap sets on every
  code-mode program's SDK requests) and any request naming `inbox` through
  `CalendarCopyConfirmation`, answering 409 `copy_choice_required`. The create
  route refuses only agent runs (`is_agent_run`), so an owner routine step
  creates events. Code-mode agents never see the calendar tools
  (`agent_code_mode::covered_by_code_sdk`), so the routes and the SDK docs are
  what reach them; the web, which opens one copy, sends no `inbox` and is not
  checked.
- The create route refuses an agent run (403 `confirmation_required`): a
  program creates through a session review (`CreateCalendarEvent`) or the
  harness's `POST /cognition/calendar/events/create-confirmed`
  (`CreateConfirmedCalendarEvent`, the SDK's `calendar.createConfirmed`),
  never an event the user has not seen.
- No provider field says whose calendar it is. An inbox syncs every calendar
  its account can see under its own address, and Google gives `accessRole`
  `owner` to anyone with manage rights, on a colleague's primary calendar too;
  Outlook stores only `canEdit`; `is_primary` is false on a person's own other
  calendars. `VisibleCalendar::contributes_to_availability` is the nearest
  signal: the user's Busy switch in Settings → Calendar, on for every calendar
  until they turn it off, since booking links always counted every calendar
  and one setting must mean the same everywhere. Every SQL reader of
  `calendar_availability_preferences` defaults it with
  `COALESCE(preference.contributes_to_availability, true)`; change them
  together. With meetings they are in, it is their own schedule for agents,
  for `TeamSourceOccurrence::is_personally_busy` and for booking links'
  busy time (`calendar_scheduling`'s `MacroCalendars::busy`); the last two
  decide "in the meeting" with `labels::attends_meeting`, which counts a
  guest row, or an organizer row on a writable copy with other guests.
  `viewer_can.organize` stays a
  capability, since writing a calendar lets the user act as its organizer, so
  `EventRole::of` and the SDK's `eventRole` count it only on such a
  calendar, and `ReadCalendarEvent` reports anything else as
  `on_visible_calendar`. Microsoft Graph names the mailbox owner as organizer
  on every event of a read-only calendar such as Outlook's holidays, and the
  normalizer turns that into an own attendee row, so both role readers give no
  role (not `guest`) for that row on a read-only event. Gate it on
  `is_read_only`, never on availability: the copy rules read the role of the
  copy the user organizes, which may be off availability. The entity carries
  its canonical copy's flag, and a writable copy outranks a read-only one, so
  a meeting the user organizes keeps its role when a read-only calendar shows
  it too. The calendar's name is what tells an agent whose it is: Google names
  a person's primary calendar after them or their address. `domain::labels` is
  the one place these rules live: the agent tools read `CalendarLabels` and
  `EventRole::of` from it, and search rows, which agents read as often as
  occurrences, get the same answer through `CalendarEventLabelReader`, which
  labels every hit (`EventLabels::of`) from one read of the requester's
  calendars and inboxes. Search reaches it as a trait object the host injects,
  so it needs no outbound code from this crate. `off_schedule_summary` is the
  plain sentence for an event that is not the user's: `ReadCalendarEvent` and
  `NameSearch` both give it, because models follow it more reliably than the
  fields behind it.
- A series Google split off another without moving it in time has the id
  `<parent>_R<first start>`, a UID of its own and the parent's `created`; a
  split that moved it gets an unrelated id. A change to a `_R` series' recurrence
  answers with a new event, new id and UID at `sequence` + 1, and leaves the old
  id, and every later `_R` slice of that parent, a cancelled tombstone Google
  refuses to patch (`badRequest`). The entity follows the UID, so the echo lands
  on a new entity: `delete_copy` retires the old id's source in the same request,
  or the old entity keeps every occurrence until the tombstone syncs, and
  `truncate_recurring_event` reads a tombstone as gone, so a delete from a copy
  or later slice that has not synced yet retires it too.
- A write to one Google occurrence (edit, delete, answer, add guests) finds
  Google's instance by its original start (`instance_id_at`). Google's
  `events.instances` lists an instance where it is now, so the one-day window
  around the original start misses an occurrence moved further; the lookup
  then takes the series' live exception with that `originalStartTime` from
  the `iCalUID` listing. Only an occurrence missing from both is gone: an
  edit or invite is refused (`OccurrenceNotFound`), and a delete or answer
  refreshes the series and writes nothing. Each write's span records
  `instance_lookup` (`near`, `moved`, `none`).
- Copies of one meeting pair by `calendar_meeting_uid(ical_uid)`, not the raw
  UID: Exchange gives a meeting it imports from an invitation its own UID that
  wraps the original after `vCal-Uid`, and the SQL function unwraps it, so an
  Outlook copy of a Google meeting pairs with its Google copies in
  `meeting_copies`, the mention preview, `event_export`, the channel-shared
  search scope and email invitation matching (`pg/invitations.rs`), where an
  Outlook inbox's invitation card resolves to that inbox's own copy and answers
  as it.
- Preserve the conservative OOO refresh hint on write outcomes and sync reports;
  its contract is in [team sharing](../../docs/design/calendar-team-sharing.md).
  Retirements carry it per event (`RetiredCalendarEvent::team_ooo_changed`): only
  removing a source whose typed `event_type` is out of office raises it, since
  every sync of a removed meeting's attendees reaches their teammates' calendars
  and the hint blanks their overlay. An Outlook event's changes reach viewers
  through its `calendar_projection_outbox` row, whatever wrote them: the row's
  trigger raises the hint only when the event's typed `event_type` was or is
  out of office, a revision still waiting keeps the hint of every change it
  carries, and `CalendarProjectionRelay` sends it, after publishing the row to
  the calendar topic. A Macro write to an Outlook event (create, edit, answer
  or delete) therefore sends no refresh and no topic event of its own
  (`persist_echo_as`, `announce_retirements`); the Google guest copies it
  aligns still hear it from the mutation, since no relay announces them.
  Outlook discovery refreshes viewers only when a calendar was added, removed
  or changed, and raises the hint for the calendar changes Google's calendar
  list raises it for (`upsert_calendar_tx`). Each of those changes is also in
  the change log, since a refresh only makes calendar caches read it: a
  removed calendar logs `DeleteCalendar`, and a change to its Teams meetings
  (`online_meeting_providers`) logs `UpsertCalendar`.
- Postgres text and `jsonb` cannot hold U+0000, and the Outlook sync retries
  the same event first, so a write that fails on every retry holds back its
  whole calendar. `upsert_event`, which every Google, Outlook and mutation
  write of an event goes through, therefore first removes NUL characters from
  the event's text (title, description, location, names, addresses,
  recurrence lines, attendees, overrides, decline messages) and from every
  string and key of its raw payload (`src/outbound/pg/nul_characters.rs`, as
  the mail store's `email_db_client::parse::nul_characters` does). One warning,
  `removing NUL characters from a calendar event`, names the `fields`, never
  their values, with `calendar_id` and `provider_event_id`. Identifiers are
  left alone.
- The Outlook sync (`src/domain/outlook.rs`) refreshes a page's events one
  at a time, first pending id first, and retries that id after any error, so
  one error blocks the calendar. An event the adapter cannot normalize is not
  an error: it comes back as `OutlookEventRefresh::Unreadable` with the Graph
  property it rejected, and the sync skips it, as Google never shows an event
  it cannot normalize. The event is absent: a copy stored before is retired
  (`OutlookCalendarProgress::Unreadable`), since without the calendar error
  Google shows beside its old copy a stale copy would look current, but its
  page membership stays so later tombstones resolve. The round still finishes
  as a clean sync. The warning `skipping an Outlook event Macro cannot read`
  and the `calendar.outlook_sync` span carry `calendar_id`,
  `provider_event_id` and `rejected_field`. A series imports without an
  occurrence the adapter cannot read (`OutlookEventRefresh::Refreshed`'s
  `skipped`), warning `skipping an Outlook occurrence Macro cannot read` with
  its `occurrence_id`, and the span adds `skipped_occurrences`. A secondary
  calendar has no v1.0 delta, so each of its rounds lists and reads every
  event again. A mailbox's own read-only calendars (holidays, Birthdays:
  `OutlookCalendar::is_system`, read-only, not shared with the mailbox and
  owned by it) are marked `calendars.system_calendar` at discovery, and
  their next round starts a day after one finishes
  (`SYSTEM_CALENDAR_SYNC_INTERVAL`), as Google's system calendars do. Sync
  health gives them the same day, so booking does not read them as stale.
  A read-only calendar someone shared keeps two-minute rounds, and so does
  one subscribed from the web, which Graph lists as shared with no owner.
  Discovery marks that one `calendars.web_subscription`
  (`OutlookCalendar::is_web_subscription`: read-only, not the default, no
  owner), and logs an `UpsertCalendar` when the mark changes, since calendar
  caches refetch a calendar only when the log names it.
  `VisibleCalendar::is_subscription`, which draws the web's subscription icon
  and the agent's `isSubscription`, reads it for Outlook and the calendar id
  for Google (`is_google_subscription`: system calendars, and calendars added
  by URL under `@import.calendar.google.com`, whatever role Google reports).
  `20261201001618_log_subscription_calendars_after_release.sql` logs both
  kinds once more for caches that refetched from an older instance during the
  release that introduced them. The sync's cadence still follows `system_calendar` only. A first import (a calendar never synced, in a scan from
  scratch) lists this month and next first (`OccurrenceRange::near_window`,
  a `calendarView` snapshot on any calendar, with
  `OutlookCalendarLease::near_window` set), then the whole window in a scan of
  its own (`calendar_outlook_work.whole_window_scan_id`), so what the user
  looks at first arrives first, and an event deleted between the two is still
  retired. The near window reads its events closest to now first
  (`nearest_first`, from the start and end each `OutlookPageMember` carries
  from the listing), so this week comes before the rest of the two months;
  every other page reads in ID order. A near-window page's span records
  `untimed_members`, which read last. Each listing page is ordered on its
  own, so a near window longer than a page (the listing asks for 1,000
  occurrences a page) is ordered page by page. The near
  window's events are read twice. Nothing marks the
  calendar synced or materialized, or its account ready, before the whole
  window finishes, so every coverage reader (sync health and booking, team
  availability, the syncing banner) still sees a first import in progress.
  `checkpoint_outlook_calendar` reports both milestones (`OutlookCheckpoint`):
  the span records `milestone` (`near_window_imported`,
  `first_sync_finished`), and the log `an Outlook calendar's first import
  reached a milestone` carries `since_discovery_s`, the only measure of time
  to the current month, since spans are sampled.
  Google needs no such order: its first import writes each calendar's whole
  window from one snapshot within seconds. A delta round lists only changes,
  so it also reads again the members with no stored copy that an older `READER_REVISION` read (stamped
  in `calendar_outlook_members.reader_revision`, NULL from builds before
  it; a member found with a stored copy is stamped instead): a parser fix brings skipped events back without anyone touching
  them, and a skip costs no read until the event changes or the revision
  rises. Discovery does not fail on a
  mailbox time zone Macro cannot map to IANA either: `OutlookDiscovery`
  stores the account's calendars with no `time_zone`, which every reader
  treats as unknown, as it does a Google calendar's zone it cannot read
  (reminders and automatic declines anchor all-day dates at UTC, team
  availability reports the zone missing). The warning `ignoring an Outlook
  mailbox time zone Macro cannot map` and the span carry `unmapped_time_zone`.
- An Outlook calendar counts for team reads once certified
  (`snapshot_normalization_version`, [team sharing](../../docs/design/calendar-team-sharing.md#outlook-calendars)):
  `checkpoint_outlook_calendar`'s finish certifies a full scan and keeps a
  delta round's certificate, unless a listed event has no stored copy
  (`has_unreadable_events`), and the sync and an edit's echo
  (`calendar_echo`) store a series missing an occurrence it could not read
  under no role, even when it compares unchanged (`verify_source_access`
  withdraws a stored role on a read under none). Discovery keeps an
  uncertified calendar's coverage and schedules the full scan instead
  (`rescan_for_verification`): a `canEdit` change restarts
  the scan, and a calendar holding an unreadable event gets none, or it would
  be scanned on every discovery. A copy written under another role since the
  last round reaches discovery only until the next round finishes, so that
  finish schedules the full scan itself (`holds_stale_role`).
- A calendar's sync error reaches calendar caches only as an `UpsertCalendar`
  change-log entry, since they read the calendar list once and then follow
  the log. Google and Outlook log one when the shown error
  (`visible_calendar_sync_error_tx`, past
  `CALENDAR_SYNC_FAILURE_BADGE_THRESHOLD` failures) appears or is reworded
  (`failure_changes_sync_error_badge`) and when the round that clears it
  commits, never on a routine round (Outlook polls every two minutes).
  Outlook also nudges open clients at those same moments
  (`fail_outlook_calendar` reports a shown or reworded badge,
  `OutlookCheckpoint::RoundFinished` a cleared one), with the out-of-office
  hint raised as for any coverage failure. Teammates' rows already move at the
  first failure, below the threshold, since the overlay leaves out an account
  or calendar with a stored error; their clients catch that up within the
  60-second team cache. A repeat of the shown failure stays quiet, so an
  outage does not refresh every client on every retry. Google nudges after a
  run in which a calendar failed on its own (`report.team_ooo_changed`), not
  on the badge itself, and not when the badge clears.
  Outlook logged none before November 2026;
  `20261105002046_log_outlook_calendars_for_their_sync_error.sql` logs every
  visible Outlook calendar once so caches that missed a change refetch it.
- An Outlook calendar also shows an issue while an automatic invitation reply
  stays unconfirmed past five minutes. Readers show it from
  `calendar_outlook_declines.unconfirmed_at`, never from the clock, so the
  change log can carry it: the observation that finds the reply still
  unconfirmed past its timeout sets the mark and logs `UpsertCalendar`, and so
  does the confirmation that clears it (`observe_away_submission`, true for
  either). The round's finish then nudges the inbox's viewers, with no
  out-of-office hint, and its `calendar.outlook_sync` span records
  `reply_issue_changed`. The issue appears at the first observation after the
  five minutes (checks run every two minutes), and only while the calendar's
  sync runs. `20261203221633_log_outlook_calendars_for_discovery_and_reply_changes.sql`
  marked the replies already overdue and logged every visible Outlook
  calendar once, for caches that missed a reply issue, a removed calendar or
  a Teams change before December 2026.
- A person's own color for a calendar lives in `calendar_color_preferences`
  (user, calendar), never in `calendars.color`, which every Google and
  Outlook sync overwrites; `upsert_calendar_tx` is that column's only writer.
  Both calendar list readers (`list_visible_calendars` and the change log's
  `list_calendars_by_ids`) join it for the viewer as `custom_color`, so add a
  column to both. `set_calendar_color` (`src/outbound/pg/calendar_color.rs`)
  checks the calendar is the requester's (owned or delegated inbox), writes or
  deletes the row and, only when it changed, logs `UpsertCalendar` for the
  calendar's inbox in the same transaction; the domain then nudges the inbox's
  viewers (`calendar_changed`, no out-of-office hint). Every viewer of the
  inbox rereads the calendar with their own color, so a delegate's choice is
  theirs alone. The provider never sees it.
- Every calendar failure writer stores its `CalendarSyncFailure` in
  `calendars.last_sync_error_kind` beside `last_sync_error`, and each round that
  clears the error clears it; a failure stored without one reads as permanent.
  `CalendarSyncHealthReader` (`src/outbound/pg/sync_health.rs`) combines it with
  the account status, whose meaning differs by provider: Google's `error` is a
  permanent account failure and `pending` a retry, while Outlook's `error` only
  echoes one calendar's failure. Booking availability reads it.
- A sync of a `ready`, already synced account stays `ready`, on Google as on
  Outlook, including after a re-grant that kept calendar access, whose sync tokens
  survive. Any other state is catching up and marks it `syncing`: a first import,
  a retry, or a return from `disabled` or `reauth_required`. The web's
  `Syncing your calendar…` banner and its 5 second poll read that state.
- A Google grant has the calendar capability only with both scopes in
  `GOOGLE_CALENDAR_SCOPES`. The broad `calendar` scope that grants from before
  the August 2026 narrowing still report never counts (`GOOGLE_CALENDAR_FULL_SCOPE`),
  so nothing syncs such an account. The sync scheduler's hourly round
  (`services/calendar_service/src/calendar_outbox.rs`) turns it off as a grant
  that loses calendar does (`disable_calendar_capability_tx`: account
  `disabled`, local copy removed), the maintenance Outlook runs on each claim.
  The calendar view names the inbox with a Reconnect prompt even while another
  inbox works, and a new grant re-imports it.
- Every write that re-arms a `calendar_sync_outbox` row (`published_at = NULL`)
  also sets `armed_at = now()` and decides `routine`: true for a sync of an
  already synced account, false for an import someone waits on, unchanged when
  it only re-delivers the same round (the reaper). The drain publishes by
  those two columns (`services/calendar_service`'s `AGENTS.md`), so a re-arm
  that skips them puts its row in the wrong place in the queue.
- The team out-of-office overlay (`src/outbound/pg_team/ooo.rs`) starts from
  the viewer's teammates and reaches sources through
  `calendar_event_sources_out_of_office_idx` on the source's typed
  `event_type`. Filtering on the payload's `eventType` alone makes Postgres
  unpack every source on every primary calendar in the tenant (about 1.8 s per
  call in production before October 2026).
- `claim_outlook_calendar` runs its maintenance on every poll, so each statement
  must cost index probes when nothing needs it. Work of unclaimable accounts and
  deleted calendars stays due, so find candidates per claimable account through
  `calendar_outlook_work_account_due`, never by walking the global due order.
  Find replaced generations and expired windows as ranges of
  `calendar_outlook_work_account_generation`. An `ON CONFLICT DO UPDATE ... WHERE`
  locks every conflicting row even when the `WHERE` is false: pre-filter rows
  it would not change, or concurrent claims serialize on those locks.
  calendar-service runs eight claim loops (`OUTLOOK_SYNC_LOOPS`), so the
  maintenance runs at eight loops' claim rate. A claim skips an account
  that holds a live lease, so each mailbox has at most one item in flight
  and uses at most one of its three Graph slots, as Google's one job per
  account does. Two claims racing for an account both pick its first due row,
  which `SKIP LOCKED` and the re-checked lease give to one of them.
- A Graph call Macro's own request admission refuses (the per-mailbox gate,
  shared with mail sync) reaches the calendar as
  `CalendarProviderErrorKind::Deferred` with the gate's delay. The Outlook sync
  then releases the lease to retry after that delay
  (`defer_outlook_calendar`, 5 s when none is named, at most 15 min), and
  records no failure, attempt or badge, since nothing reached Microsoft. A
  throttle from Microsoft itself is still a transient failure. Every minute
  the sync logs `Outlook calendar sync queue depth` with `due_items` and
  `oldest_due_seconds`, which are the claimable rows waiting and the longest
  wait.
- Google's per-inbox request gate (the calendar service's sliding window,
  shared with calendar mutations) refuses with `Deferred` too, naming its
  window, since a refused call is not counted. A Google account round
  (`GoogleCalendarBackfillService::backfill`) stops at the first refusal
  instead of isolating each calendar left, records no failure, skips the
  calendar-list reconcile, and releases its lease through
  `defer_google_backfill`, which keeps the job's `started_at`; the calendar
  service hides the delivery for `retry_after`, at most five minutes, inside
  the reaper's 15-minute stall threshold. The next delivery's claim hands
  back that `round_started_at`, and the walk skips every calendar whose
  `synced_at` is at or after it, so an inbox with more calendars than one
  window admits reaches all of them over a few deliveries. A rate limit
  Google itself returns stays a transient failure of that calendar, as
  Microsoft's do. The `backfill` span records `calendars`,
  `calendars_reached`, `resumed_from` (calendars earlier deliveries of the
  round synced), `outcome` (`complete`, `deferred`), `retry_after_s` and
  `deferred_until`, and each deferral logs `deferring a Google Calendar
  account round at the inbox's request limit` with the same fields.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
