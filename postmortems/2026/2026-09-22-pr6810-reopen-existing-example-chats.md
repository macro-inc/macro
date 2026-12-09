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
source: enriched
---

# fix(getting-started): reopen existing example chats

[#6810](https://github.com/macro-inc/macro/pull/6810), merged 2026-09-22.

## Symptom

Each click on the same Getting Started example created another chat and sent its starter prompt again.

## Root cause

`getting-started.tsx` passed only the prompt into the create flow, and the saved progress contained no mapping from example buttons to chats.

## Fix

`getting-started-chat.ts` reopens the stored chat when present and suppresses duplicate clicks during creation. `getting-started-state.ts` and `getting-started-store.ts` persist the mapping per account in the browser. A failed creation clears its pending guard.

## How it was found

_not recorded_

## Prevention

The chat, state, and store tests in `apps/web/src/features/getting-started/` cover persistence, account and button isolation, duplicate clicks, and retry after failure.

## Prior art

None found.
