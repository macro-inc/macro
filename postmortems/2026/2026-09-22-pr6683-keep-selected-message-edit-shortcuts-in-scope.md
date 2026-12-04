---
pr: 6683
title: "fix(channel): keep selected message edit shortcuts in scope"
date: 2026-09-22
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-channel-hotkeys.ts"
  - "apps/web/src/features/channel/Channel/tests/selection-hotkeys.test.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-hotkeys.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(channel): keep selected message edit shortcuts in scope

[#6683](https://github.com/macro-inc/macro/pull/6683), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- 33 focused tests pass across six files, including seven new real nested-dispatch tests; three failed on the original implementation.
- Covers incoming and own root/reply selections, parent action with no selection, Escape, and composer typing.
- Full web TypeScript check and `just check` pass.
- Browser after-video confirms both incoming-selection protection and own-message editing.
- Updated the channel browser guide.

## Prior art

_not recorded_
