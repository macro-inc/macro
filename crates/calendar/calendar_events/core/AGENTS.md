# calendar_events_core

The domain: models, ports and services. No I/O. Family guide: [`calendar_events`](../AGENTS.md).

## Map

- `invitations`: Email invitation identity lookup and action policy.
- `acting`: The clicker's owned inboxes.
- `calendar_color`: A person's own color for a calendar.
- `capabilities`: What a viewer may do with an event, following Google's guest permissions.
- `changes`: The per-email-link calendar change log.
- `copies`: Which copy of a meeting held by several of the user's inboxes a change addresses.
- `events`: Kafka event models for the calendar topic.
- `ics`: iCalendar export of calendar events.
- `join_requests`: Asking to join a calendar event shared with a channel.
- `labels`: What says whose calendar an event is on, and what the user is there.
- `meeting_links`: Macro meeting links carried by calendar events.
- `models`: Domain models.
- `mutations`: User-initiated calendar mutation policy.
- `ports`: Domain ports.
- also: `reminder_dispatch`, `replacement`, `service`, `providers`, `outlook`, `team`, `team_availability`, `time_zone`
