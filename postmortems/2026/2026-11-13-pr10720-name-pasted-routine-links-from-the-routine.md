---
pr: 10720
title: "fix(mentions): name pasted routine links from the routine"
date: 2026-11-13
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): name pasted routine links from the routine

[#10720](https://github.com/macro-inc/macro/pull/10720), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A routine link pasted into a composer becomes a routine mention with no saved label. Routine chips only used that saved label, so the chip read "Loading..." forever, in the composer and in the sent message.

## Fix

- The routine chip falls back to the routine's own name from its preview read when the saved label is empty, and to "Routine" if the read hasn't answered, never "Loading...".
- Unit tests for the three cases, plus a pasted-link case in the routine mention browser fixture.

MACRO-5485

Macro agent session: https://macro.com/app/agent/9381599f-83ab-59b2-882b-e3a99d12247b

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx`

## Prior art

_not recorded_
