---
pr: 5194
title: "fix(channels): paginate list channels (temp)"
date: 2026-07-27
area: "channels"
crates:
  - "channels"
  - "web"
paths:
  - "apps/web/src/lib/queries/channel/channels.ts"
  - "apps/web/src/lib/queries/channel/tests/channels.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/channel-list-types.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/inbound/list_router.rs"
  - "crates/channels/src/inbound/list_router/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): paginate list channels (temp)

[#5194](https://github.com/macro-inc/macro/pull/5194), merged 2026-07-27.

## Symptom

The channel list could omit channels beyond the first 100.

## Root cause

The web query used a single unpaginated `getChannels` call, and the channel list handler returned a bare array.

## Fix

`crates/channels/src/inbound/list_router.rs` accepts cursor and limit parameters and returns items with a next cursor. `apps/web/src/lib/queries/channel/channels.ts` follows each cursor and accumulates the channels through the updated storage client.

## How it was found

_not recorded_

## Prevention

`crates/channels/src/inbound/list_router/test.rs` adds coverage for paginated responses and forwarding the cursor and limit to the service.

## Prior art

None found.
