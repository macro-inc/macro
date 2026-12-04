---
pr: 11963
title: "fix(email): open emails without waiting on an unresponsive local cache"
date: 2026-11-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/observability.md"
severity: user-facing
source: backfilled
---

# fix(email): open emails without waiting on an unresponsive local cache

[#11963](https://github.com/macro-inc/macro/pull/11963), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Opening an email, from a reference in a channel message or anywhere else, could
show only the loading logo for as long as the browser's local GraphQL cache was
not answering reads. Before an open thread requests its messages, it asks that
cache whether the route is an unsynced local draft. When the cache stopped
answering, the lookup failed only at the cache's 10 s read timeout, and a failed
lookup then made the thread read the cache only, never the server. The thread
appeared only once the cache recovered, while the server answered every request
quickly.

A second path in the same code could starve the lookup on a busy cache: every
cache change started a new lookup and discarded the answer already in flight,
and the cache coordinator keeps reporting changes while its queue stays busy.

The view's `email.thread` phase followed only the query's loading state, which
stays false while the query waits for that lookup, so traces showed none of it.

## Fix

```
before                               after
open thread                          open thread
 └ identity lookup in local cache     └ identity lookup in local cache
     ├ answers → request thread           ├ answers → request thread
     └ times out (10 s)                   └ no answer within 1 s, or it fails
         → read the cache only               → request the thread from the
           (no request until the               server, answer not stored;
            cache recovers)                    the cache's answer takes over
                                               when it arrives
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/graphql/thread.test.ts`

## Prior art

_not recorded_
