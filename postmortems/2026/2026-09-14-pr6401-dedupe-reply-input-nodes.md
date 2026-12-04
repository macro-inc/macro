---
pr: 6401
title: "fix(channels): dedupe reply input nodes"
date: 2026-09-14
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/utils/message-actions.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): dedupe reply input nodes

[#6401](https://github.com/macro-inc/macro/pull/6401), merged 2026-09-14.

## Symptom

Clicking Reply again on a message could insert a second reference to the same message
into the draft.

## Root cause

`buildReplyTargetValue` did not deduplicate existing reply-target nodes by target
message ID.

## Fix

`apps/web/src/features/channel/Thread/utils/message-actions.ts` parses existing
reply-target nodes and returns the draft unchanged when it finds the same message ID. A
new selection from an already referenced message therefore preserves the original
reference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
