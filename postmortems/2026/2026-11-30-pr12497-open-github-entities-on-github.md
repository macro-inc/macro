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
source: backfilled
---

# fix(magic-chip): open GitHub entities on GitHub

[#12497](https://github.com/macro-inc/macro/pull/12497), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Clicking the pull request row in a Magic Chip opened the in-app PR block once the PR had synced. It should take you straight to the pull request on GitHub, like PR mentions already do.

## Fix

- The chip's PR row is always a link to the PR's GitHub URL. A plain click opens it through `openExternalUrl`, so the desktop and mobile apps hand it to the system browser; modified clicks keep the browser's own link behavior.
- The Merge button beside it is unchanged.
- The row carries `internal-link` so an editor's link hover menu doesn't open over the chip, and its `href` is set only for an allowed link scheme.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.test.tsx`

## Prior art

_not recorded_
