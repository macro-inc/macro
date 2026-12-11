---
pr: 723
title: "fix(calls): withhold call and channel previews the caller may not view"
date: 2026-12-10
area: "calls"
crates:
  - "call_core"
  - "channels_core"
  - "channels_inbound"
  - "channels_outbound"
paths:
  - "apps/web/src/lib/queries/preview/fetchers.ts"
  - "apps/web/src/lib/queries/share/share-permissions.test.ts"
  - "apps/web/src/lib/queries/share/share-permissions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreviewOneOfFourAllOfType.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreviewOneOfFour.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreviewOneOfSevenAllOf.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreviewOneOfSevenAllOfType.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreviewOneOfSeven.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreviewOneOf.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/callRecordPreview.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/getBatchChannelPreviewRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/withCallId.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai/sessions/agent_trigger/outbound/src/discussion_context.rs"
  - "crates/comms/call/AGENTS.md"
  - "crates/comms/call/core/src/models.rs"
  - "crates/comms/call/core/src/ports.rs"
  - "crates/comms/call/core/src/service.rs"
  - "crates/comms/call/core/src/service/test/access.rs"
  - "crates/comms/call/core/src/service/test/previews.rs"
  - "crates/comms/call/core/src/service/test.rs"
  - "crates/comms/call/inbound/src/axum_router.rs"
  - "crates/comms/call/outbound/src/pg_call_repo/test.rs"
  - "crates/comms/channels/AGENTS.md"
  - "crates/comms/channels/core/src/models.rs"
  - "crates/comms/channels/core/src/ports.rs"
  - "crates/comms/channels/core/src/service.rs"
  - "crates/comms/channels/core/src/service/test.rs"
  - "crates/comms/channels/inbound/src/axum_router.rs"
  - "crates/comms/channels/inbound/src/axum_router/test.rs"
  - "crates/comms/channels/outbound/src/pg_channels_repo.rs"
  - "crates/comms/channels/outbound/src/pg_channels_repo/tests.rs"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/calls/namespace.ts"
  - "postmortems/2026/2026-12-10-pr723-withhold-call-and-channel-previews-the-caller-may-not-view.md"
  - ".sqlx/query-f545fe76ae88f9c61445146beef83650cfc70ba30214951c36058b9ddab1702c.json"
severity: user-facing
source: written
---

# fix(calls): withhold call and channel previews the caller may not view

[#723](https://github.com/macro-inc/macro-internal/pull/723).

## Symptom

`POST /call/record/preview` returned the name, channel name and times of any
call id to any signed-in caller. `POST /channels/preview` returned the name
and type of any channel id, including private channels and direct messages
(whose name lists their members), to any signed-in caller.

## Root cause

`CallService::get_batch_call_record_previews` read previews from the
repository, which documents that it checks no access, and returned them as
they were; the handler doc said it mirrored the document preview's lack of
per-id checks. The channel repository computed `has_access` per row, but the
service used it only to hide the profile picture and resolved and returned the
name and type for every row. Its rule also left out team members who have
not joined a team channel.

## Fix

Call previews ask entity access for each found call, the same check
`GET /call/record/{call_id}` makes. A call the caller may not view, like one
entity access no longer finds, comes back `does_not_exist` with only its id:
web bundles that predate `no_access` have no case for it and would drop the
whole preview batch. An access check that cannot run fails the batch. Channel
previews return `no_access` with only the id for a row without `has_access`,
before resolving the name, and `has_access` now follows entity access's
channel role rule: public, an active participant, or a member of a team
channel's team. `POST /channels/preview` refuses more than 100 ids with a 400
before any lookup, like the call route, and the Share dialog asks for its
channel names in batches of 100.

## How it was found

Code reading of the batch preview routes.

## Prevention

`call_core` tests `previews_withhold_calls_the_caller_may_not_view` and
`previews_fail_when_access_cannot_be_checked`; `channels_core` test
`channel_previews_withhold_channels_the_viewer_may_not_view`; repository test
`batch_preview_access_follows_channel_roles` covers participants, outsiders,
team members and left participants across channel types; `channels_inbound`
test `batch_preview_refuses_more_than_the_cap_before_any_lookup` and the web
test of `shareChannelNamesQueryOptions` batching.

## Prior art

- `d600fb459f1` (port of channel previews to the channels service): computed
  `has_access` but did not withhold the preview without it.
- `a038de46b63` (call batch preview endpoint): added the route without per-id
  access checks.
