---
pr: 8329
title: "fix(web): prevent GitHub status failures from refreshing lists"
date: 2026-10-20
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.suspense.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/queries/auth/github-link.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(web): prevent GitHub status failures from refreshing lists

[#8329](https://github.com/macro-inc/macro/pull/8329), merged 2026-10-20.

## Symptom

Scrolling a virtualized list on iOS could replace it with a skeleton and reset its scroll position after a connection-status failure.

## Root cause

`PullRequestMention.tsx` retried a failed status query on remount and could read pending resource data, suspending the list.

## Fix

Passive mentions disable retry on mount and preserve known connection status without reading pending data. `github-link.ts` explicitly refreshes status after OAuth and keeps refresh failure separate from authorization.

## How it was found

_not recorded_

## Prevention

`PullRequestMention.suspense.test.tsx` covers remounts, retries, cached status, and OAuth refresh behavior.

## Prior art

- [#8194](https://github.com/macro-inc/macro/pull/8194): Earlier fix preventing PR mentions from suspending the composer.
