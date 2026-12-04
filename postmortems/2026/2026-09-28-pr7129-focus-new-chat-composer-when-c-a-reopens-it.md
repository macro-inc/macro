---
pr: 7129
title: "fix(agents): focus new-chat composer when c\u2192a reopens it"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): focus new-chat composer when c→a reopens it

[#7129](https://github.com/macro-inc/macro/pull/7129), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Pressing `c`→`a` while already on the agents workspace's new-conversation page called `showComposer()`, which was a no-op in that state (selected/page already undefined/'new') — nothing remounted, so the one-shot `autofocus` on `ChatComposer` never refired and the composer stayed unfocused.
- Wire `registerFocus` into `<NewChatPage>` inside `AgentsView.tsx`, mirroring the existing pattern in `HomeAgentComposer`, and call it imperatively from `showComposer()`'s no-op branch.

## How it was found

_not recorded_

## Prevention

- [x] `just check` (biome/oxlint/ast-grep) passes on the changed file
- [x] `bunx tsc --noEmit` passes with no new errors
- [ ] Manual browser repro (focus an agent session → press `c` then `a` → composer should be focused) — blocked in this environment: the dev-backend email login OTP for user@example.com never arrived after several resends, so I could not complete login to exercise this interactively. Root cause and fix are verified at the code level (matches the working `HomeAgentComposer` pattern); recommend a quick manual check before merge.

## Prior art

_not recorded_
