---
pr: 14382
title: "fix(agent-approvals): send timeline activity to a channel's participants, so request cards arrive live"
date: 2026-12-06
area: "agent-approvals"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/server.rs"
  - "services/document_storage_service/src/service/activity.rs"
  - "services/document_storage_service/src/service/activity/timeline.rs"
  - "services/document_storage_service/src/service/activity/timeline/test.rs"
  - "postmortems/2026/2026-12-06-pr14382-send-timeline-activity-to-a-channel-s-participants-so-request-cards-arrive-live.md"
severity: user-facing
source: written
---

# fix(agent-approvals): send timeline activity to a channel's participants, so request cards arrive live

[#14382](https://github.com/macro-inc/macro/pull/14382).

## Symptom

An agent's approval card did not show up in the owner's open DM with the agent
until a reload. The agent's own messages in the same DM did arrive live.

## Root cause

The DSS timeline publisher sent timeline activity, which includes agent request
cards, only to connections the gateway counted as watching the channel (opened
or pinged within 60 s). Channel messages go to every participant. A tab stops
pinging while it is hidden, so a viewer who looked away while the agent worked
missed the card. The channel view has no catch-up when the tab becomes visible
again. A failed watcher lookup dropped the card for everyone: on dev, the first
approval card ever posted was lost when `/track/channel/{id}` returned a body
that could not be decoded.

## Fix

Timeline delivery now reaches the channel's current participants and its
watchers, filtered to those who can still view it, which is the same audience
as `message_update`. Either lookup alone still delivers when the other fails.

## How it was found

The card path was compared with credential cards (#13474): both use the same
ingestion and delivery code, so the card kind was not the cause. Dev logs showed
`failed to resolve timeline activity viewers` at the moment the first approval
event was consumed. Comparing audiences showed that messages go to participants
while timeline facts go to watchers.

## Prevention

`timeline/test.rs` checks that a participant who is not watching receives the
activity, and that a failed watcher lookup still reaches the participants. Both
tests fail with watchers-only delivery.

## Prior art

- [#13474](https://github.com/macro-inc/macro/pull/13474): added
  `AgentRequested` to the channel timeline so request cards show in it, read and
  live. The live path still reached only watchers.
- [#6674](https://github.com/macro-inc/macro/pull/6674): introduced inline
  system activity and its watcher-only live delivery.
