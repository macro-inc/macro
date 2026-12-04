---
pr: 10729
title: "fix(mentions): save a pasted routine link's name on the mention"
date: 2026-11-13
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/routine-paste.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): save a pasted routine link's name on the mention

[#10729](https://github.com/macro-inc/macro/pull/10729), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

#10720 made a pasted routine link's chip show the routine's name, but only on screen: the mention node kept its empty label, so the sent message was stored without the name. Anything that reads the stored message without a preview read (agents, plain-text renderings) still had no name. Other mention types already write the resolved name back to the node.

## Fix

- A routine mention with no saved label writes the routine's name onto the node once the routine read answers. A label picked from the mention menu is kept.
- New channel composer browser test: paste a routine link, see the named chip, send, and check the sent message carries the name. The composer fixture now calls `initializeLexical()` so decorators render.
- The routine mention fixture uses a made-up id and drops a screenshot hook.

MACRO-5485

Macro agent session: https://macro.com/app/agent/9381599f-83ab-59b2-882b-e3a99d12247b

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/features/channel/Input/browser-test/routine-paste.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/RoutineMention.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/routine-mention.tsx`

## Prior art

_not recorded_
