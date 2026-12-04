---
pr: 9560
title: "fix(agents): remember the last picked effort for new conversations"
date: 2026-11-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/primitives/preferred-effort.test.ts"
  - "apps/web/src/features/agents-view/primitives/preferred-effort.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): remember the last picked effort for new conversations

[#9560](https://github.com/macro-inc/macro/pull/9560), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

The New conversation composer dropped the chosen reasoning effort after every send and on every mode switch, so each new conversation started back on the runtime's or plan's default.

## Fix

```
pick effort -> saved per user, per runtime and model
new conversation -> use the saved effort while the model still offers it
                    otherwise fall back to the default
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/primitives/preferred-effort.test.ts`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`

## Prior art

_not recorded_
