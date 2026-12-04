---
pr: 8194
title: "fix(channels): keep PR mentions from suspending the composer"
date: 2026-10-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.suspense.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): keep PR mentions from suspending the composer

[#8194](https://github.com/macro-inc/macro/pull/8194), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Pasting a PR mention can hide the entire channel composer, and messages containing PR mentions can be delayed. After a GitHub connection-status request fails, `isFetched` remains true during a retry, allowing the mention to read pending query data and suspend its surrounding UI.

## Fix

- Use `queryReadyGate` before reading connection status. Keep the mention visible while status is unknown; render a plain link only when a resolved status requires it.
- Add a regression using the real auth query and TanStack observers, covering composer focus and message visibility through linked, unlinked, and failed retry outcomes.
- Document the retry verification procedure in the channel agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.suspense.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx`

## Prior art

_not recorded_
