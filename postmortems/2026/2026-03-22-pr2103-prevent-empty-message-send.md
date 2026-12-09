---
pr: 2103
title: "fix(new-channels): prevent empty message send"
date: 2026-03-22
area: "new-channels"
crates: []
paths:
  - "js/app/packages/channel/Input/SendAction.tsx"
  - "js/app/packages/channel/Input/create-input-commands.ts"
  - "js/app/packages/channel/Input/tests/create-input-commands.test.ts"
  - "js/app/packages/channel/Input/tests/input-slots.test.tsx"
  - "js/app/packages/channel/Input/utils/sendable-content.ts"
severity: user-facing
source: enriched
---

# fix(new-channels): prevent empty message send

[#2103](https://github.com/macro-inc/macro/pull/2103), merged 2026-03-22.

## Symptom

The channel composer could submit an empty message.

## Root cause

`SendAction` checked only pending attachments, and `createInputCommands` did not validate sendable content.

## Fix

Use `hasSendableInputContent` in the send button and command handler. The helper checks trimmed input and attachment count so attachment-only messages remain sendable.

## How it was found

_not recorded_

## Prevention

Added empty and attachment-only send tests in `channel/Input/tests/create-input-commands.test.ts` and an empty-input button test in `channel/Input/tests/input-slots.test.tsx`.

## Prior art

None found.
