---
pr: 9869
title: "fix(tags): match tag pills to email participant pills"
date: 2026-11-05
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/TagPill.tsx"
  - "apps/web/src/features/property/tags/TagsRow.tsx"
severity: user-facing
source: enriched
---

# fix(tags): match tag pills to email participant pills

[#9869](https://github.com/macro-inc/macro/pull/9869), merged 2026-11-05.

## Symptom

Tag pills looked more prominent than neighboring email participant pills after the
shared button redesign.

## Root cause

Outline tag pills inherited a transparent fill and stronger border from the shared
outline variant.

## Fix

`apps/web/src/features/property/tags/TagPill.tsx`, `EntityRowTags.tsx`, and
`TagsRow.tsx` use the participant-style fill and border for outline tags. The email
thread drops its redundant local fill override.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
