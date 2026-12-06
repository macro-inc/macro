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
source: enriched
---

# fix(channels): keep PR mentions from suspending the composer

[#8194](https://github.com/macro-inc/macro/pull/8194), merged 2026-10-19.

## Symptom

Pasting a pull request mention could hide the channel composer, and messages containing those mentions could be delayed.

## Root cause

In `PullRequestMention.tsx`, `isFetched` stayed true after a failed connection-status request and allowed a read of pending data during retry.

## Fix

Guard the status read with `queryReadyGate`. Keep the mention visible until a resolved status requires converting it to a plain link.

## How it was found

_not recorded_

## Prevention

`PullRequestMention.suspense.test.tsx` and `PullRequestMention.test.tsx` in the Lexical Markdown decorator directory cover composer focus and message visibility across linked, unlinked, and failed retries.

## Prior art

- [#8047](https://github.com/macro-inc/macro/pull/8047): It added the fallback to a plain link when the account is unlinked.
