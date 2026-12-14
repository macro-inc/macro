---
pr: 1455
title: "fix(discussion): keep the page jump arrow steady while scrolling"
date: 2026-12-14
area: "discussion"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/discussion/page-jump.test.ts"
  - "apps/web/src/components/discussion/page-jump.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: written
---

# fix(discussion): keep the page jump arrow steady while scrolling

[#1455](https://github.com/macro-inc/macro-internal/pull/1455).

## Symptom

On long documents, tasks, Word documents and initiative overviews, the jump
button's arrow flicked to the other direction and back as a scroll began, most
visibly during the button's own jump up from the bottom.

## Root cause

At the very top and bottom, `pageJumpDirection` overrode the arrow with an edge
rule but never updated the stored scroll trend. Leaving an edge, by hand or by
the jump's own glide, showed the older trend again until the reader had moved
12px. Only a jump down held the trend during its glide. A scroll that revealed
the hidden button also showed the last trend before turning.

## Fix

The edges now set the trend in `nextScrollTrend`. The button's own jump holds
the arrow in either direction until it lands, the reader acts, or `scrollend`
reports it stopped short. A scroll that reveals the hidden button sets the arrow
from its first move.

## How it was found

Reported while trying the button after it shipped.

## Prevention

`createPageJump` tests drive a fake scroll area through a jump up from the
bottom (with a bounce mid-glide), leaving each edge, and a revealing scroll by
wheel, scroll key and half-pixel steps. The first three failed on the old code.

## Prior art

None found.
