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
source: enriched
---

# fix(discussion): land on a linked message that loads after the wait

[#12762](https://github.com/macro-inc/macro/pull/12762), merged 2026-12-01.

## Symptom

A linked Discussion message could highlight without scrolling into view when it loaded late.

## Root cause

The scroll helper and host readiness waits started a deadline before the message or preceding layout existed.

## Fix

Wait for rendering in `scrollToRenderedTarget` and start the deadline when the target appears. Remove readiness timeouts in the hosts while maintaining cancellation on user input or navigation.

## How it was found

A cold mobile Discussion load in development reproduced the delay beyond the previous deadline.

## Prevention

Extend `scroll-to-rendered-target.test.ts`, `EntityConversation.test.tsx`, `DocumentDiscussion.test.tsx` and `project-collaboration.test.tsx` for late readiness.

## Prior art

None found.
