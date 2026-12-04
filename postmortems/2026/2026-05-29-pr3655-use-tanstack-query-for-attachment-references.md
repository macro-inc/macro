---
pr: 3655
title: "fix(references): use tanstack query for attachment references"
date: 2026-05-29
area: "references"
crates: []
paths:
  - "js/app/packages/block-call/component/sidepanel/CallSidePanelSections.tsx"
  - "js/app/packages/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/core/component/ReferencesModal.tsx"
  - "js/app/packages/queries/storage/attachment-references.ts"
  - "js/app/packages/queries/storage/keys.ts"
severity: user-facing
source: enriched
---

# fix(references): use tanstack query for attachment references

[#3655](https://github.com/macro-inc/macro/pull/3655), merged 2026-05-29.

## Symptom

Opening attachment reference surfaces could make repeated storage service requests for the same entity.

## Root cause

`References.tsx`, `ReferencesModal.tsx`, and the call and Markdown side panels each fetched references through separate resources.

## Fix

`attachment-references.ts` adds a shared TanStack Query hook keyed by entity ID and type. All four consumers use it so they can share cached data and deduplicate requests.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
