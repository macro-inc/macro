# Team calendar sharing

Team calendar sharing lets a current Macro teammate read a projection of events
another member can access through their connected calendars. Google remains the
authority for the connected account's upstream access. Macro owns the separate
decision to show that account's synced content to a Macro teammate.

This document describes the implementation contract and the rollout work needed
before enabling it in an environment. A checklist item below is a release
requirement, not a claim that the check has already passed.

## Permission boundaries

| Boundary | What it authorizes |
| --- | --- |
| Google OAuth scopes | Operations Macro may request as the connected Google account. |
| Google calendar ACL, event visibility, and Workspace policy | The representation Google returns to that connected account. |
| Current Macro team membership and the sharer's setting | A read-only Macro projection from an eligible synced source. |
| A viewer's independent Google access | Actions and content available through that viewer's own Google credentials. |

A Macro team share does not invite anyone, change a Google ACL, confer editing or
RSVP rights, or make an attachment or meeting accessible in its original service.
The teammate does not need a Google grant to view the Macro projection. If they
also have their own authorized copy, that independent access remains separate.

Google itself maintains organizer and attendee calendar copies. Those copies can
have different local properties and sharing contexts. A default-visibility event
can become visible through an attendee's shared calendar. Consequently, neither
organizer ownership nor the organizer calendar's ACL alone describes every
attendee copy's disclosure. See Google's [sharing model][google-sharing] and
[event propagation model][google-copies].

An event's `iCalUID` is useful for correlation, not authorization. Each team read
starts from one current eligible provider source and uses that source's normalized
event, occurrence, and exception snapshots. It must never fill missing details
from a richer canonical event or another user's copy. Team-derived access does
not become a new source for another team's access.

Projection identities distinguish each eligible source copy. Two copies of the
same meeting shared by the same member can appear separately because their
visible details and contribution to that member's availability can differ.

Google ACL `owner` means calendar manager access; it does not establish that the
connected account is the calendar's data owner. OAuth read permission also does
not itself describe consent to team redistribution. The release must accurately
disclose Macro's sharing behavior and review existing consent against the
[Google API Services User Data Policy][google-data-policy].

## Sharing and browsing

The user's sharing choice applies to their current Macro teammates:

| Setting | Teammates see |
| --- | --- |
| `busy_only` — default | Generic occupied intervals from synced calendars, without event titles, descriptions, guests, meeting links, or source calendar names. |
| `all` | Details from each eligible source for ordinary events. Private and confidential events remain generic busy intervals. |
| `none` | No access through this person's team calendar share. |

Browsing covers all eligible synced calendars, including subscriptions and
calendars directly visible through delegated accounts. It is not limited to
meetings the sharing member organizes or attends. A subscribed coworker's busy
event may therefore appear as shared source content without claiming that the
sharing member is personally busy; projections explicitly identify whether the
event contributes to personal availability.

This includes synced system calendars and calendars unchecked in Google's
calendar view. Unchecked (`selected = false`) is different from hidden from
CalendarList; ingestion does not request Google's hidden-list entries.
Directly delegated sources are shared under the delegate's own Macro setting,
not the source owner's setting. A source owner's `none` does not revoke a
delegate's independent access or sharing choice. Disclosures and consent review
must cover this behavior before activation.

Busy-only and private-event projections use a separate response shape, rather
than blanking fields on a full event object. Details are allowed only for
default/public visibility. An explicit private/confidential instance restricts
details, and an instance cannot unhide a private/confidential series. Google now
documents propagation of stricter recurring-instance visibility across a series;
preserving the instance field is defensive and does not assert that independent
private-instance behavior has been reproduced against Google.

Team projections are read-only. They are not ordinary owned event entities for
editing, deletion, RSVP, drag/reschedule, invitation, or copy-as-event-mention
actions. A team view does not expand calendar search or generic event-detail
authorization. Attendee `self` flags in detailed projections describe the viewer,
not the source calendar account.

The existing team out-of-office overlay also follows the server gate and reads
only primary-calendar out-of-office events with default or public visibility.
Busy-only sharing, including the default for a member who never chose, shows
each one as a plain out-of-office block without its title; `all` adds the title;
`none` hides it. Gate-off deployment suppresses that overlay, and its absence is
not a claim that the person has no time off.

Calendar refresh notifications carry `team_ooo_changed`. Only an explicit `false`
lets the frontend retain OOO rows and open details while refetching. The server
certifies this for unchanged sources, changes to sources that were and remain
non-OOO, and retiring sources stored as non-OOO, including a delete through Macro
and a cancellation from a sync, provided no calendar metadata or coverage failure
makes the result uncertain. The overlay reads sources by their typed `event_type`,
so a source stored as anything else never fed it. A clear blanks the overlay and
its sidebar list until the refetch lands, and one meeting's removal reaches every
attendee's inbox sync, so a hint on ordinary meetings flashes the whole team's
calendars. OOO edits (including becoming private or ceasing to be OOO), retiring an
OOO source, sharing changes, and disconnects require immediate clearing. Missing
or malformed hints from older servers also clear immediately. Outlook follows
the same rule per event: publishing an Outlook event's change raises the hint
only when the event was or is OOO, and a calendar discovery raises it only for
the calendar changes a Google calendar list raises it for. The 60-second cache
expiry and session-reset behavior remain in force.

Team projections and availability use server-confirmed source copies. An offline
edit can appear immediately in the editor's own calendar through the mutation
queue, but does not change what teammates see or their availability results until
the server commits the provider-backed change and the shared projection refreshes.
Queued local edits never enter the team projection cache.

## Personal availability

Browsing and availability answer different questions. The availability tool
computes a person's busy time from:

- Every calendar they can see through their own or delegated inboxes, until they
  turn its **Busy** switch off in Settings → Calendar.
- Meetings on any eligible source where one of their owned email addresses is a
  guest, or organizes it with other guests on a writable copy, even if that
  source calendar is otherwise excluded.

Booking links have always counted every calendar, and one switch serves booking,
team availability and agents, so the default follows booking: turning a
calendar off is the user's choice, and nothing that blocked their booking links
stops blocking them on its own. The source model does not prove Google data
ownership, so a coworker's calendar the user subscribes to or manages counts
until they turn it off. (Before November 2026 team availability counted only
primary calendars by default, behind the `enable-calendar-team-sharing` flag.)
Delegated addresses do not establish the user's personal attendance. Provider
`self` flags alone are also insufficient on subscribed calendars. A solo entry
naming the user as its organizer, and the mailbox organizer row Microsoft Graph
puts on every event of a read-only calendar, are not meetings.

Cancelled, transparent, declined, birthday, and working-location entries do not
block time. Instance cancellation, attendee responses, and transparency override
the master where supplied. Accepted, tentative, and unanswered invitations can
block time. All-day intervals use each source calendar's IANA timezone, including
23/25-hour days and transitions that skip midnight; there is no UTC or requester
timezone fallback for a missing source timezone.

Google timed events whose start equals their end are preserved as point events.
They appear in direct calendar reads and permitted detail-sharing views when
their instant is at or after the query start and before its end. They occupy no
busy time and produce no busy-only or private masked block. The grid displays a
point marker without inventing a duration; creating or changing an event's time
still requires a positive duration.

Copies are correlated by the sharing person, event UID, and original recurrence
identity. Equal intervals collapse. Disagreeing copies contribute their known
busy intervals conservatively and make free time unknown. Moving one occurrence
does not make it a different original recurrence instance.
A point copy disagreeing with a positive-duration copy remains a conflict. A
point recurring master does not erase its positive-duration exceptions, and a
provider update from a duration to a point removes the previous busy interval.

`GetTeamAvailability` always includes the requester. With `userIds` omitted it
includes the current team; a supplied list narrows to those teammates plus the
requester, and an empty list checks only the requester. Unknown IDs never broaden
the selection. At most 100 selected teammates plus the requester are supported.
Larger selections return guidance to supply a smaller `userIds` list.
The requester's own setting of `none` does not prevent reading their direct
calendar sources for their own availability.

The domain computes merged busy intervals and coverage; the AI adapter and
`POST /calendar-events/team/availability` (the SDK's
`calendar.teamAvailability`) each forward one service call. Its result contains no event titles or meeting metadata.
`freeWindows` is omitted unless every requested person and the entire requested
range have complete coverage. Hidden sharing, absent calendars, incomplete or
stale sync, access changes awaiting resync, unknown IDs, invalid all-day zones,
conflicting copies, or truncation prevent a confident common-free result.
Known busy intervals can still be useful when coverage is unknown.
Those intervals come only from currently eligible sources: stale or revoked
copies are withheld entirely, including from browsing.

A malformed live event, recurring exception, or instance fails that calendar's
sync batch; it is never silently dropped while declaring the range complete.
The failed batch cannot advance its sync token or materialized coverage. A durable
calendar/account sync error withholds teammate access and free-time claims until
a successful retry represents the data. Genuine cancellation tombstones and
occurrences outside the requested range remain valid omissions.

Coverage requires recent successful account sync (currently within 15 minutes),
successful calendar state, materialization covering the requested range, and
source snapshots verified under the calendar's current access role. A calendar
must also carry the current strict-normalization version; a legacy worker's sync
completion is insufficient evidence of complete coverage. The all-day
source query pads local dates around the UTC range; final intervals are converted
using their own source zones and clipped to the exact requested instants.

A quiet poll may continue serving its recent verified snapshot while the account
is syncing. The first actual source or calendar change withdraws account
freshness in the same transaction; teammate reads remain unavailable until the
account finishes successfully. This prevents partially applied event moves from
creating false free time. Starting a retry does not clear a known sync failure.

Queries are bounded to the existing materialized horizon: one year past to two
years future, at most 370 days per request. Availability loads at most 20,000
source occurrences and reports at most 100 merged busy intervals per person.
Exceeding a bound never silently turns missing events into free time. Common
free windows cover the specified range only; working hours, travel, desired
meeting duration, and booking guarantees are outside this tool's contract.

## Provider changes and revocation

Current membership and sharing policy are checked on each server read. A
projection revision invalidates continuation cursors when relevant source or
entitlement facts change, and the service checks the revision again after reading
the page. Client caches must be discarded on the team-sharing refresh event,
account changes, and logout. A server denial must not leave previously cached
team details visible.

Provider access is asynchronous. Each calendar refresh reads the full CalendarList;
the implementation does not depend on incremental CalendarList to detect role
changes. Google documents that incremental CalendarList omits changes confined
to read-only fields such as ACLs. A detected access-role change clears the
calendar's sync/materialization state. Each source also records the access role
under which its snapshot was verified; mismatched or unverified snapshots are
ineligible until refreshed. Availability remains unknown while reconciliation
is incomplete.

Provider requests carry the calendar role observed for their exact account and
calendar before the request starts, including user edits. Persisting a delayed
response never labels it with a newer role merely because that role is now in the
database. If the role changed while an edit was in flight, its old-role snapshot
is withheld from teammates until reconciliation. Ordinary edits under the same
role remain eligible and preserve incremental sync. An identical response can
verify a snapshot only when its captured role still matches the current role.

Google may invalidate sync tokens after ACL changes; a `410` requires source
reconciliation. A full resync must remove absent copies and replace redacted
content rather than retaining old detail fields. Confirmed disconnection or loss
of a source removes that source's entitlement. A separately authorized remaining
copy may still be visible. See [Google sync semantics][google-sync].

Push notifications are hints: Google says they can be dropped, contain no event
payload, and require channel renewal. Keep the existing scheduler/polling recovery
active, and measure provider-revocation detection latency during rollout. A
provider ACL change is not an instantaneous Macro notification; the service must
not promise immediate revocation before it has observed the provider change.
See [Google push notifications][google-push].

The synced set is bounded too. CalendarList is a user's subscribed list, not an
enumeration of every theoretically accessible calendar. The current ingestion
selects calendars with event-reading access; free/busy-only Google calendars are
not a promise of complete event coverage in this release. Google may restrict or
omit guests and event fields; another source must never be used to reconstruct
those hidden fields.

### Outlook calendars

Outlook calendars follow the same certification, with Microsoft Graph's
`canEdit` as the access role: the calendar's role is `writer` when Graph says
the mailbox can edit it and `reader` otherwise, and each source records the
role its read observed, as Google's do. Graph has no other access level to
compare, so a `canEdit` change is the role change: discovery reads every
calendar every five minutes, clears the calendar's coverage and restarts its
scan, so every event is read again under the new role.

An Outlook calendar is read in rounds of many steps, and its discovery runs
apart from them, so discovery does not clear an uncertified calendar's
coverage as Google's calendar-list sync does. It schedules a full scan instead:
the primary calendar's next round reads every event rather than its delta,
and a secondary calendar, which reads every event each round, needs none. The
round that finishes a full scan certifies the calendar, a delta round keeps a
certificate it had, and a source written since the last round under another
role (an edit's echo carrying the role from before a change) schedules another
full scan, from discovery or from the round that finishes before it. A first
import certifies nothing until its whole window is in.

The Outlook sync skips an event or a recurring occurrence it cannot normalize,
so the user's own calendar keeps syncing, where Google's fails the calendar.
Team reads stay closed to what it skipped: a round that leaves a listed event
without a stored copy does not certify its calendar, and a series read,
by the sync or by an edit's echo, without one of its occurrences is stored
under no role, even when it matches the stored copy. Discovery schedules no
full scan for such a calendar, since one would skip the event again; it counts
for teammates once the event is readable or gone and one full scan has read
the calendar since. A calendar removed from the mailbox loses its sources,
coverage and certificate, and is imported anew if it is listed again.

## Rollout

The server gate is `CALENDAR_TEAM_SHARING_ENABLED`, default `false`. It must be
configured consistently for document storage, calendar service, and every AI/MCP
host exposing the availability tool. The web gate is
`enable-calendar-team-sharing` (local override
`VITE_ENABLE_CALENDAR_TEAM_SHARING`). A client gate is not an authorization
boundary. Keep the existing calendar sync gate enabled for accounts participating
in the rollout.

1. Apply the migrations, regenerate SQLx metadata, and deploy the server
   code with the team-sharing gate disabled. The migration marks existing
   calendars unverified while preserving their sync tokens and materialized
   coverage, so old workers can continue incremental polling. A new strict worker
   clears that state when it first observes an unverified calendar, including
   empty calendars that may contain previously skipped provider data, and requires
   a full resync. The normalization version and database
   invalidation trigger prevent legacy worker writes from certifying strict
   coverage. Drain all old calendar workers before activation and confirm the
   new workers have reconciled the calendars participating in release checks.
   Keep sharing disabled throughout the mixed-version deployment.
   Refresh existing source snapshots
   before expecting complete availability; do not backfill verification roles
   merely from a calendar's current role. The next normal calendar-list sync
   forces a full refresh for retained sources whose verification role is missing
   or mismatched, including pre-migration snapshots. A source written before the
   calendar's last committed sync forces none: a refresh keeps a stored copy
   newer than Google's along with its old role, so that source stays unverified
   until it changes at Google instead of rebuilding its calendar on every poll.
   Let scheduler/watch recovery
   drive this verification while the gate is off; monitor Google quotas and
   catch-up progress before activation. Outlook calendars synced before Outlook
   certified its snapshots (November 2026) start at version 0 too: each
   secondary calendar is certified at the end of its next round, and each
   primary calendar reads every event once, in the full scan its next discovery
   schedules: the same Graph reads as a first import's whole window.
2. Verify disclosures and the busy-only default in the sharing settings. Confirm
   that switching to details clearly covers subscribed/shared calendars too, and
   that availability inclusion is a separate setting.
3. Validate real Google accounts and separate browser sessions in an isolated
   internal/dev environment. The server gate enables sharing across its entire
   environment; a small web cohort does not restrict backend exposure or the AI
   tool. Activate the production server gate deliberately for the whole environment
   only after the release checks pass. A production rollout limited to selected
   teams requires an additional server-side team allowlist before that mode is
   used; it is not part of this change.
   The same restriction applies to a team pilot in a shared dev environment.
   Gate-off deployment, migration checks, and sync reconciliation may proceed
   first; opening the global gate is not a substitute for isolated fixtures.
4. Verify source freshness, resync failures, unavailable coverage, invalidated
   cursors, and unauthorized/disabled responses before expanding the cohort.
5. Expand only after the checks below pass with the deployed provider integration.

Release checks:

- [ ] Busy-only serializes no event metadata; private/confidential stays masked
  under details sharing, including recurrence snapshots.
- [ ] A teammate without a Google connection can browse the permitted Macro view.
  They cannot edit, RSVP, invite, or use ordinary event-detail routes through it.
- [ ] A subscribed coworker's events are browsable but do not block the subscriber
  unless the subscriber attends or explicitly includes that calendar.
- [ ] Requester inclusion, unknown IDs, `none`, unavailable accounts, truncation,
  per-source all-day timezones, DST, declined instances, and moved instances are
  covered by domain tests and the tool renderer shows uncertainty.
- [ ] Sharing downgrade, team departure/removal, source disconnect, calendar
  removal, Google role downgrade, and a missed webhook remove stale access and
  cached details; a remaining independent entitlement is preserved.
- [ ] Real Google fixtures confirm role-downgrade/redaction and recurrence payload
  behavior. Synthetic normalization tests alone do not establish provider behavior.
- [ ] Timed point events reconcile successfully, appear at query boundaries, and
  never create busy duration. Read-only DEV provider checks confirmed three
  equal-endpoint timed events with `endTimeUnspecified` absent. Fixtures for
  explicit `endTimeUnspecified` payloads remain required; unsupported payloads
  must leave coverage unknown, never imply free time.
- [ ] Relevant Rust tests, SQLx preparation, generated API/tool/SDK artifacts,
  TypeScript checking, `just check`, and browser verification pass.

Rollback: disable the server gate in all read/AI hosts first, then disable the web
flag and discard client team-query caches. Leave sharing preferences and additive
schema in place. Calendar sync and users' own Google access continue independently;
rollback must not revoke OAuth, mutate Google ACLs, or delete connected calendars.
After fixing the issue, reconcile source snapshots and repeat the internal-team
checks before enabling reads again.

## Implementation references

- [Team policy and source models](../../crates/calendar/calendar_events/src/domain/team.rs)
- [Source repository](../../crates/calendar/calendar_events/src/outbound/pg_team.rs)
- [Availability calculation](../../crates/calendar/calendar_events/src/domain/team_availability.rs)
- [AI adapter](../../crates/calendar/calendar_events/src/inbound/team_toolset.rs)
- [HTTP adapter](../../crates/calendar/calendar_events/src/inbound/team_router.rs)
- [Database workflow](../development/database.md)

[google-sharing]: https://developers.google.com/workspace/calendar/api/concepts/sharing
[google-copies]: https://developers.google.com/workspace/calendar/api/concepts/inviting-attendees-to-events
[google-data-policy]: https://developers.google.com/terms/api-services-user-data-policy
[google-sync]: https://developers.google.com/workspace/calendar/api/guides/sync
[google-push]: https://developers.google.com/workspace/calendar/api/guides/push
