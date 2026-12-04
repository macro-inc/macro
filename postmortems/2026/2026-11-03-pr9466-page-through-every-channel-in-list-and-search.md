---
pr: 9466
title: "fix(sdk)!: page through every channel in list and search"
date: 2026-11-03
area: "sdk"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "sdk"
  - "sdk-docs"
paths:
  - "crates/agent_code_mode/src/domain/documentation.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "packages/sdk-docs/reference/src/entities/channels/namespace/classes/ChannelNamespace.md"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
severity: user-facing
source: enriched
---

# fix(sdk)!: page through every channel in list and search

[#9466](https://github.com/macro-inc/macro/pull/9466), merged 2026-11-03.

## Symptom

SDK channel listing stopped at 100 channels, and name search missed channels beyond that page.

## Root cause

`ChannelNamespace.list()` and the name branch of `search()` only fetched the first page of `GET /comms/channels` and ignored its continuation cursor.

## Fix

Use a shared `records()` generator in `packages/sdk/src/entities/channels/namespace.ts` to follow every cursor. Return an async generator from `list()` and search all pages for name matches.

## How it was found

_not recorded_

## Prevention

`packages/sdk/src/entities/channels/namespace.test.ts` covers listing and name search across pages.

## Prior art

None found.
