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
source: backfilled
---

# fix(web): prevent GitHub status failures from refreshing lists

[#8329](https://github.com/macro-inc/macro/pull/8329), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Scrolling virtualized lists in the native iOS app remounted PR mentions and
retried a failed GitHub connection-status query. A pending resource read
could replace the surrounding list with its loading skeleton and reset the
scroll position.

## Fix

- Prevent passive PR mentions from retrying failed status requests on
  remount or suspending the surrounding UI.
- Preserve confirmed link status through refetch failures.
- Refresh status explicitly after OAuth, including inactive queries and
  disabled observers, without reporting a status-refresh error as an OAuth
  failure.
- Cover remounts, pending retries, cached status, and OAuth refresh races;
  update the channel verification guide.

The final diff contains only frontend code, regression tests, and docs.
It works with the existing backend. GitHub grant recovery and its dependent
reconnect client change are being reviewed separately in #8359.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.suspense.test.tsx`

## Prior art

_not recorded_
