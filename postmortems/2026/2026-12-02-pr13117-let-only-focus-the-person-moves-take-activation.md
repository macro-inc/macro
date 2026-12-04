---
pr: 13117
title: "fix(split-layout): let only focus the person moves take activation"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(split-layout): let only focus the person moves take activation

[#13117](https://github.com/macro-inc/macro/pull/13117), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

After a Shift-click opens a new split, the split the click came from still sometimes ends up active while the keyboard is in the new one. The earlier fix ordered focus changes and activations by when they happened. That cut the mismatch on dev to about 1 in 6 Shift-clicks from the Tasks and Mail lists, but didn't remove it.

A focus trace of a failing Shift-click on dev shows the remaining path:

| Time | Event |
| --- | --- |
| +8 ms | The press focuses the row in the list. |
| +159 ms | The new split becomes active. |
| +189 ms | The list puts focus back on its row as it re-renders. No press or key comes from the person. |
| +212 ms | The tracker activates the old split, because that focus came more than 90 ms after the activation. |
| +234 ms | The new split takes its own focus, 22 ms later, inside the settle window, so nothing takes activation back. |

## Fix

The split focus tracker now lets only focus that the person moved claim activation. A focus change counts only if a press or key came after the latest activation, in addition to the existing rule that it lands more than 90 ms after that activation. A capture-phase `pointerdown` or `keydown` on the document records when the person last acted, as it happens, so the tracker's late effects compare event times.

Two kinds of focus still claim activation without a press or key the document hears:

- Focus that lands on an iframe. A click into an embedded page, such as a code block's HTML preview or a canvas artifact, goes only to the iframe's own document. Mail's message bodies render in a shadow root, whose presses the document still hears.
- Focus after the active split has closed. Removing the active split leaves no activation to answer, and the next focus picks its successor, including when the app closes the split rather than the person.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx`
- `apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx`
- `apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts`

## Prior art

_not recorded_
