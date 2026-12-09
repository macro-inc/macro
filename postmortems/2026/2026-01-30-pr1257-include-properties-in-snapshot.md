---
pr: 1257
title: "fix(ai): include properties in snapshot"
date: 2026-01-30
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/utils/snapshotMention.ts"
severity: user-facing
source: enriched
---

# fix(ai): include properties in snapshot

[#1257](https://github.com/macro-inc/macro/pull/1257), merged 2026-01-30.

## Symptom

Entity mention snapshots omitted entity properties.

## Root cause

`js/app/packages/core/component/LexicalMarkdown/utils/snapshotMention.ts` generated snapshots without fetching property values from the properties service.

## Fix

`snapshotMention.ts` maps supported block names to properties-service entity types and converts the fetched property values. It formats those values as YAML front matter in the snapshot.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
