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
source: backfilled
---

# fix(desktop): stop the agent composer rewriting itself mid-send on Enter

[#12392](https://github.com/macro-inc/macro/pull/12392), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-49: Agent composer throws 'Attempted to assign to readonly property' (Lexical) when sending with Enter

## Fix

Sending cleared the host draft inside Lexical's Enter command, so the composer's draft effect replaced the editor contents there: its `editor.read()` committed and froze the in-flight update, and the caret update that followed mutated the frozen selection. The effect now skips the draft the composer clears itself while sending (the editor is cleared right after).

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-49/evidence/after-unit-test.log`: the same test passes: the prompt is sent, the draft and editor are empty, and no Lexical error is reported. `/home/eric/state/factories/desktop-factory/log/fixes/df-49/evidence/after-agents-view-and-builder-suites.log`: 407 tests in `src/features/agents-view` and `LexicalMarkdown/builder` pass.
- **Checks:** `just check`, `bunx vitest run src/features/agents-view src/lib/core/component/LexicalMarkdown/builder`, apps/web `tsc` (only 3 errors, all in untouched test files: platformFetch.test.ts and backfill-contract.test.ts).

## Prior art

_not recorded_
