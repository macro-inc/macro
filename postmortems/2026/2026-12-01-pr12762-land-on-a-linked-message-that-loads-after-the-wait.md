---
pr: 12762
title: "fix(discussion): land on a linked message that loads after the wait"
date: 2026-12-01
area: "discussion"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.test.tsx"
  - "apps/web/src/features/projects/project-collaboration.test.tsx"
  - "apps/web/src/features/projects/project-collaboration.tsx"
  - "apps/web/src/lib/core/messages/EntityConversation.test.tsx"
  - "apps/web/src/lib/core/messages/EntityDiscussion.tsx"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(discussion): land on a linked message that loads after the wait

[#12762](https://github.com/macro-inc/macro/pull/12762), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A link to a Discussion message gave up its scroll ten seconds after the link opened, whether or not the message had rendered by then. A Discussion that loaded slowly therefore showed the message highlighted but left the page where it was, even when the reader had touched nothing. On dev, a cold first open of a person's page on a phone took 12–30 s to load its Discussion; warm opens land in under 1.5 s.

## Fix

- `scrollToRenderedTarget` waits for the message however long it takes to render. Its ten-second deadline now starts when the message first renders, and bounds only the landing: a smooth scroll that layout keeps interrupting.
- The waits a host runs before the helper, for its own layout above the Discussion, no longer time out: `EntityDiscussion`'s `scrollReady` wait (a record's header and Pipelines cards, a document's editor) and the project discussion's wait for its description.
- What ends a wait is unchanged: the reader scrolling, typing or pressing (`USER_SCROLL_EVENTS`), the message landing, or the view going away.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/DocumentDiscussion.test.tsx`
- `apps/web/src/features/projects/project-collaboration.test.tsx`
- `apps/web/src/lib/core/messages/EntityConversation.test.tsx`
- `apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts`

## Prior art

_not recorded_
