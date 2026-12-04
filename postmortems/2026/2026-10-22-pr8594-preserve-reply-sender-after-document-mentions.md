---
pr: 8594
title: "fix(home): preserve reply sender after document mentions"
date: 2026-10-22
area: "home"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/home/components/home-press.test.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(home): preserve reply sender after document mentions

[#8594](https://github.com/macro-inc/macro/pull/8594), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

A reply containing document chips can create a document-mention notification just after its reply notification. Home only recognized reply and user-mention events when choosing the sender, so a reply in your own thread could become **You in #Engineers** even though someone else wrote it.

## Fix

- Use the latest scoped notification's sender for Home thread rows, including document mentions and reactions; fall back to the thread author only when there are no notifications.
- Add a regression covering the reply, later document mention, done state, and subsequent bot response.
- Document the sender rule and reproduction steps in the web and Home guides.

<details>
<summary>Browser evidence</summary>

The real Home row in an isolated Chromium fixture after the document-mention event arrives. Ambient providers and surrounding app chrome are stubbed; this is a component reproduction, not an authenticated full-app run.



</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/home-press.test.tsx`

## Prior art

_not recorded_
