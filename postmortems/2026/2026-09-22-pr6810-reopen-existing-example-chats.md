---
pr: 6810
title: "fix(getting-started): reopen existing example chats"
date: 2026-09-22
area: "getting-started"
crates:
  - "web"
paths:
  - "apps/web/src/features/getting-started/getting-started-chat.test.ts"
  - "apps/web/src/features/getting-started/getting-started-chat.ts"
  - "apps/web/src/features/getting-started/getting-started-state.test.ts"
  - "apps/web/src/features/getting-started/getting-started-state.ts"
  - "apps/web/src/features/getting-started/getting-started-store.test.ts"
  - "apps/web/src/features/getting-started/getting-started-store.ts"
  - "apps/web/src/features/getting-started/getting-started.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(getting-started): reopen existing example chats

[#6810](https://github.com/macro-inc/macro/pull/6810), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Repeated clicks on a Getting Started AI example created a new chat every time. Save each button’s chat ID in the existing user-scoped localStorage progress and reopen it on subsequent clicks, including after refresh, without resending the starter prompt. Ignore duplicate clicks while creation is pending and allow retries after failure.

Chat mappings are local to the account and browser; existing chats created before this change are not linked automatically. Updated the app agent guide to describe the behavior.

Validation:
- All 22 Getting Started tests pass, covering persistence, account/button isolation, duplicate clicks, and failed creation retries.
- TypeScript and `just check` pass.
- Browser verification reached the login screen and was blocked by missing authentication.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/getting-started/getting-started-chat.test.ts`
- `apps/web/src/features/getting-started/getting-started-state.test.ts`
- `apps/web/src/features/getting-started/getting-started-store.test.ts`

## Prior art

_not recorded_
