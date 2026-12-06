---
pr: 7711
title: "fix(web): remove 'Edit with AI' document button"
date: 2026-10-07
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentAiEditBar.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
severity: user-facing
source: enriched
---

# fix(web): remove 'Edit with AI' document button

[#7711](https://github.com/macro-inc/macro/pull/7711), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`Notebook.tsx` removes the standalone Edit with AI button above the Markdown discussion area. `DocumentAiEditBar.tsx` and the unused notebook state for that component are removed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
