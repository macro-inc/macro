---
pr: 12788
title: "fix(search): Cmd+K's search draft lists events for type:calendar alone"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/queries/embedded-search.test.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/lib/queries/soup/graphql/first-page.goldens.json"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): Cmd+K's search draft lists events for type:calendar alone

[#12788](https://github.com/macro-inc/macro/pull/12788), merged 2026-12-01.

## Symptom

Entering only `type:calendar` in the Cmd+K search draft returned no calendar events.

## Root cause

`embedded-search.ts` compiled the base and operators separately. The base pinned the unnamed calendar leg to the nil ID before the two trees were combined.

## Fix

Merge the operators into the base before compiling and add the tag tree afterward. Read the base at request time so it follows loaded flags.

## How it was found

_not recorded_

## Prevention

`embedded-search.test.ts` checks that a calendar-only draft returns only calendar events.

## Prior art

None found.
