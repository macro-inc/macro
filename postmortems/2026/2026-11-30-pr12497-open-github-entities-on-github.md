---
pr: 12497
title: "fix(magic-chip): open GitHub entities on GitHub"
date: 2026-11-30
area: "magic-chip"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.tsx"
severity: user-facing
source: enriched
---

# fix(magic-chip): open GitHub entities on GitHub

[#12497](https://github.com/macro-inc/macro/pull/12497), merged 2026-11-30.

## Symptom

Clicking the Magic Chip pull request row could open the in-app pull request after it synced.

## Root cause

`MagicChipPullRequest` chose an in-app split for a synced entity.

## Fix

Render the row as a validated external link and use `openExternalUrl` on plain clicks. Preserve native link behavior for modified clicks.

## How it was found

_not recorded_

## Prevention

Updated `MagicChipPullRequest.test.tsx`.

## Prior art

None found.
