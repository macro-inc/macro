---
pr: 7872
title: "fix(channels): prevent Recent agent preview remount loop"
date: 2026-10-09
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): prevent Recent agent preview remount loop

[#7872](https://github.com/macro-inc/macro/pull/7872), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening Chats → Recent can freeze the main thread when a latest-message preview contains an agent-session mention. The static renderer calls the mention component directly, allowing synchronous query setup reads to become dependencies of its enclosing render effect. Live preview results then repeatedly dispose and recreate the mention and reacquire the same batch without yielding.

Render the mention through JSX so Solid establishes its normal component boundary. Preview titles still update, while the component and its query remain mounted. Add a regression test for DOM identity and mount count across a preview update, plus visible-browser verification steps in the channels guide.

Validation:
- The new regression test failed before the fix and passes afterward; all 4 StaticMarkdown tests pass.
- `just check` passes (one pre-existing oxlint warning in unchanged code).
- Verified in visible Chrome against dev using a local response override of the compiled fix: Recent loads, the preview title resolves, scrolling down and back works, and All → Recent remains responsive. This verification did not deploy a change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx`

## Prior art

_not recorded_
