---
pr: 9397
title: "fix(channels): restore message edit controls"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/InlineMessageEditor.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): restore message edit controls

[#9397](https://github.com/macro-inc/macro/pull/9397), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Message edits show only Send, leaving no attachment picker or inline cancel action.

## Fix

- Restore attachment and discard actions in the shared message editor for inline and unified edits, including thread replies.
- Use the native media picker on iOS and retain the existing Send and Escape behavior.
- Update the channel composer guide with the restored controls and interaction checks.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
