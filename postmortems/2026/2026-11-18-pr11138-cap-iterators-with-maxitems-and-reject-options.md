---
pr: 11138
title: "fix(sdk): cap iterators with maxItems and reject options they do not take"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
  - "sdk-mcp"
paths:
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/package.json"
  - "packages/sdk/src/entities/agent-sessions/activity.ts"
  - "packages/sdk/src/entities/agent-sessions/agent-session.ts"
  - "packages/sdk/src/entities/calendar/namespace.ts"
  - "packages/sdk/src/entities/calls/call-record.ts"
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/chats/chat.ts"
  - "packages/sdk/src/entities/chats/namespace.ts"
  - "packages/sdk/src/entities/crm-email-privacy/email-privacy.ts"
  - "packages/sdk/src/entities/crm/company.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/src/entities/email/thread.ts"
  - "packages/sdk/src/entities/external-chat/chat.ts"
  - "packages/sdk/src/entities/initiatives/initiative.ts"
  - "packages/sdk/src/entities/initiatives/namespace.ts"
  - "packages/sdk/src/entities/notifications/namespace.ts"
  - "packages/sdk/src/entities/notifications/notification.ts"
  - "packages/sdk/src/entities/passwords/namespace.ts"
  - "packages/sdk/src/entities/projects/namespace.ts"
  - "packages/sdk/src/entities/projects/project.ts"
  - "packages/sdk/src/entities/saved-views/namespace.ts"
  - "packages/sdk/src/entities/search/namespace.ts"
  - "packages/sdk/src/entities/search/options.ts"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/src/entities/workspace/namespace.ts"
  - "packages/sdk/src/utils/index.ts"
  - "packages/sdk/src/utils/pagination.ts"
  - "packages/sdk/tests/iterator-options.test.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): cap iterators with maxItems and reject options they do not take

[#11138](https://github.com/macro-inc/macro/pull/11138), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Agent programs pass a total `limit` to auto-paginating iterators that do not take one: `email.inbox({limit: 15})` and `documents.recent({limit: 50})`. The option was dropped silently and the loop scanned everything: one execution read 43 inbox pages and a thread per preview until its 30 s timeout; another made 27 list and 1,319 detail requests in 30 s. Code-mode programs are untyped JavaScript, so nothing caught the wrong key.

Before / after (`tests/iterator-options.test.ts`: every public auto-paginating iterator called with an unknown key, plus request counts under `maxItems`):

```
before: 0 pass, 38 fail
(fail) auto-paginating iterators > email.inbox rejects an option it does not take, naming maxItems
(fail) maxItems > email.inbox stops fetching once it has yielded maxItems threads
...
after:  38 pass, 0 fail
```

## Fix

Every public iterator is built with `iterate(method, options, allowed, source)` (`utils/pagination.ts`). It throws at the call, before any request, on an option the iterator does not take, naming the ones it does (`email.inbox does not take \`limit\`; its options are \`pageSize\`, \`sort\`, \`maxItems\`.`). It then yields at most `maxItems` items and returns before asking the source for the next item, so no page past the cap is fetched. The allow-lists are typed `Record<keyof Options, true>`, so the compiler flags one that misses an option.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/channels/namespace.test.ts`
- `packages/sdk/tests/iterator-options.test.ts`

## Prior art

_not recorded_
