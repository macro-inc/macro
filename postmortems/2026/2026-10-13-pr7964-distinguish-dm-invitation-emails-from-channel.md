---
pr: 7964
title: "fix(channels): distinguish DM invitation emails from channel invites"
date: 2026-10-13
area: "channels"
crates:
  - "channels"
  - "invite_email"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-notification/generated/schemas/channelInviteMetadata.ts"
  - "apps/web/src/lib/service-clients/service-notification/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-notification/openapi.json"
  - "crates/channels/src/outbound/notification_sender.rs"
  - "crates/channels/src/outbound/notification_sender/test.rs"
  - "crates/invite_email/src/lib.rs"
  - "crates/invite_email/src/test.rs"
  - "crates/invite_email/templates/invite_to_channel.html"
  - "docs/AGENT_GUIDE/channels.md"
  - "packages/sdk/generated/notification/types.gen.ts"
  - "packages/sdk/specs/notification.json"
severity: user-facing
source: backfilled
---

# fix(channels): distinguish DM invitation emails from channel invites

[#7964](https://github.com/macro-inc/macro/pull/7964), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
