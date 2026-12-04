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
source: backfilled
---

# fix(sdk)!: page through every channel in list and search

[#9466](https://github.com/macro-inc/macro/pull/9466), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

`GET /comms/channels` is cursor-paginated (limit 1-100, default 100), but
`ChannelNamespace.list()` and the name branch of `ChannelNamespace.search()`
read a single page and ignored `next_cursor`. A user in 1877 channels got 100
from `list()`, and name search (including for DMs) found nothing past the
first page.

## Fix

- `packages/sdk/src/entities/channels/namespace.ts`: one private `records()`
  generator follows every cursor through the shared `paginate()` helper,
  requesting the 100-channel maximum per page. `list()` and name `search()`
  both read from it.
- **Breaking:** `list()` returns a lazy `AsyncGenerator<Channel>` instead of
  `Promise<Channel[]>`, matching the SDK's other paginated lists
  (`notifications.list()`, `workspace.list()`, `email.inbox()`). Callers iterate
  with `for await` or collect with `Array.fromAsync`. No in-repo callers.
- `namespace.test.ts`: a three-page fake client proves both methods see every
  channel, send the cursor on each request, stop at a null cursor, and that name
  search matches a channel on page 2.
- Regenerated the SDK reference, the code-mode bundle (`sdk.mjs`, `--check`
  form) and `documentation.json`, whose text claimed `list()` returned all
  channels as an array.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/channels/namespace.test.ts`

## Prior art

_not recorded_
