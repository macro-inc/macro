---
pr: 1528
title: "fix(agents): pin the prompt only once it leaves the view, with a morph that always finishes"
date: 2026-12-14
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/state/pinned-prompt.test.ts"
  - "apps/web/src/features/block-agent/state/pinned-prompt.ts"
  - "apps/web/src/features/block-agent/ui/PinnedPrompt.tsx"
severity: user-facing
source: written
---

# fix(agents): pin the prompt only once it leaves the view, with a morph that always finishes

[#1528](https://github.com/macro-inc/macro-internal/pull/1528).

## Symptom

Scrolling an agent session, the latest prompt's morph into the pinned pill
often stopped half-way: a full-height bubble holding only the one-line pill
text, stuck until the next scroll, and for good when the reply ended there.

## Root cause

The morph's progress was a pure function of scroll offset (`pinProgress`):
the bubble's distance above the pin line over a morph distance. Nothing ever
settled it, so any scroll that came to rest inside that distance, or a
transcript that could not scroll further, left the morph on an in-between
frame, where the bubble's content had faded out but the shape had not shrunk.

## Fix

Two discrete states: the bubble in place, or the pill. Scroll only picks the
state (`shouldPin`: the bubble's bottom at or above the view's top edge, back
as soon as any of it returns); the morph between them runs on time
(`stepPin`, 280 ms) and keeps animating until it lands, turning around from
where it is if the state flips mid-way.

## How it was found

User report with screenshots of the stuck state; code reading of
`PinnedPrompt.tsx` matched it to the mid-progress frame of `pinFrame`.

## Prevention

Unit tests for `shouldPin`, `stepPin` and `morphSource`, including short and
streaming transcripts that can never scroll the prompt out.

## Prior art

- #1063 let the prompt scroll away with a phone conversation (same view, phone layout).
- #1089 took you to your message when you send while scrolled up (same view's scroll handling).
