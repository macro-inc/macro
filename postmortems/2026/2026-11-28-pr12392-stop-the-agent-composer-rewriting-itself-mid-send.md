---
pr: 12392
title: "fix(desktop): stop the agent composer rewriting itself mid-send on Enter"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.lexical.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): stop the agent composer rewriting itself mid-send on Enter

[#12392](https://github.com/macro-inc/macro/pull/12392), merged 2026-11-28.

## Symptom

Sending an agent composer message with Enter could log a Lexical read-only property error.

## Root cause

Clearing the host draft inside the Enter command ran the draft-sync effect. Its editor read committed the in-flight update and froze the selection just before a caret update mutated it.

## Fix

`ChatComposer.tsx` skips the draft effect for the host clear initiated by that send. The composer clears the editor immediately afterward through its normal path.

## How it was found

The new test reproduced the production stack at `Point.set` and `placeCaretAfterDraft`.

## Prevention

`apps/web/src/features/agents-view/components/ChatComposer.lexical.test.tsx` covers Enter using the real Lexical editor.

## Prior art

None found.
