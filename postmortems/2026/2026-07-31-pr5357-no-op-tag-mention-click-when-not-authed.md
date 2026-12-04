---
pr: 5357
title: "fix(tags): no_op tag mention click when not authed"
date: 2026-07-31
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/TagMention.tsx"
severity: user-facing
source: enriched
---

# fix(tags): no_op tag mention click when not authed

[#5357](https://github.com/macro-inc/macro/pull/5357), merged 2026-07-31.

## Symptom

An unauthenticated reader could trigger a tag mention's click action.

## Root cause

The handler in `TagMention.tsx` did not check whether the reader was signed in.

## Fix

The click handler exits unless `useIsAuthenticated()` reports true. The tag remains inert when authentication is missing or unresolved.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
