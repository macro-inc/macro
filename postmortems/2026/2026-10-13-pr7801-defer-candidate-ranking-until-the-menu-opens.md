---
pr: 7801
title: "fix(mentions): defer candidate ranking until the menu opens"
date: 2026-10-13
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(mentions): defer candidate ranking until the menu opens

[#7801](https://github.com/macro-inc/macro/pull/7801), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Defer mention bucket access until the menu is open, avoiding candidate gathering and ranking in closed desktop and mobile composers during channel switches.
- Add regression coverage for idle closed sources, fresh results after reopening, keyboard selection, and mobile pagination resuming after reopening.
- Update the channel agent guide with the performance and mention-menu verification flow.

## How it was found

_not recorded_

## Prevention

- `bun run test --project core src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu` — 47 tests passed across 10 files.
- `just check` — passed (non-blocking complexity warning in the existing menu component).
- Browser verification against the local frontend/dev backend on desktop and touch/mobile emulation: channel navigation, mention search, close/reopen, selection, and scrolling to load more results. Test drafts were cleared without sending messages.
- Full application type-check could not complete: the configured `typescript-native` compiler is missing from the environment. The standard TypeScript fallback was stopped after reaching approximately 17 GB of memory.

## Prior art

_not recorded_
