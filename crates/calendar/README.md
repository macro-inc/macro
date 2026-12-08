# crates/calendar

## What it is

Calendar: events, sync and sharing (`calendar_events`), scheduling links (`calendar_scheduling`), and the cal.com booking webhooks (`calcom_webhooks`).

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`calcom_webhooks`](calcom_webhooks/AGENTS.md) | Part of Calendar: receives cal.com booking-event webhooks and fires analytics events in response. |
| [`calcom_webhooks/core`](calcom_webhooks/core/AGENTS.md) (package `calcom_webhooks_core`) | Part of `calcom_webhooks`: the domain: models, ports and services. No I/O. |
| [`calcom_webhooks/inbound`](calcom_webhooks/inbound/AGENTS.md) (package `calcom_webhooks_inbound`) | Part of `calcom_webhooks`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`calcom_webhooks/outbound`](calcom_webhooks/outbound/AGENTS.md) (package `calcom_webhooks_outbound`) | Part of `calcom_webhooks`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`calendar_events`](calendar_events/AGENTS.md) | Part of Calendar: owns the stable `CalendarEvent` entity — parsing from external sources (Google Calendar, Outlook, email invitations), mutation, reminder dispatch, team … |
| [`calendar_events/core`](calendar_events/core/AGENTS.md) (package `calendar_events_core`) | Part of `calendar_events`: the domain: models, ports and services. No I/O. |
| [`calendar_events/inbound`](calendar_events/inbound/AGENTS.md) (package `calendar_events_inbound`) | Part of `calendar_events`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`calendar_events/outbound`](calendar_events/outbound/AGENTS.md) (package `calendar_events_outbound`) | Part of `calendar_events`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`calendar_scheduling`](calendar_scheduling/AGENTS.md) | Part of Calendar: personal and Macro-team booking pages — event types, availability, collective/round-robin hosts, booking limits, and the booking lifecycle. |
| [`calendar_scheduling/core`](calendar_scheduling/core/AGENTS.md) (package `calendar_scheduling_core`) | Part of `calendar_scheduling`: the domain: models, ports and services. No I/O. |
| [`calendar_scheduling/inbound`](calendar_scheduling/inbound/AGENTS.md) (package `calendar_scheduling_inbound`) | Part of `calendar_scheduling`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`calendar_scheduling/outbound`](calendar_scheduling/outbound/AGENTS.md) (package `calendar_scheduling_outbound`) | Part of `calendar_scheduling`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/calendar/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
