---
pr: 5523
title: "fix(channels): enter on edit don't make new reply"
date: 2026-08-11
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-channel-hotkeys.ts"
  - "apps/web/src/features/channel/Channel/tests/create-channel-hotkeys.test.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-hotkeys.ts"
  - "apps/web/src/lib/core/hotkey/utils.ts"
  - "apps/web/tests/e2e/local-channel-edit.spec.ts"
severity: user-facing
source: enriched
---

# fix(channels): enter on edit don't make new reply

[#5523](https://github.com/macro-inc/macro/pull/5523), merged 2026-08-11.

## Symptom

Holding Enter while saving an inline channel edit could also open a reply composer.

## Root cause

Saving returned focus to the message or thread while the same keypress was still generating repeat events.

## Fix

Consume repeat Enter events in `create-channel-hotkeys.ts` and `create-thread-hotkeys.ts` without opening a reply. Preserve ordinary Enter handling.

## How it was found

_not recorded_

## Prevention

Added repeat-key coverage in `create-channel-hotkeys.test.tsx` and `apps/web/tests/e2e/local-channel-edit.spec.ts`.

## Prior art

None found.
