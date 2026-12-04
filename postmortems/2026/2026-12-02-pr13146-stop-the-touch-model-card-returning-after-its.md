---
pr: 13146
title: "fix(agents): stop the touch model card returning after its sheet closes"
date: 2026-12-02
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/browser-test/model-selector.touch.browser.e2e.ts"
  - "apps/web/src/features/agents-view/browser-test/new-conversation.tsx"
  - "apps/web/src/features/agents-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/agents-view/views/mobile/model-selector.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): stop the touch model card returning after its sheet closes

[#13146](https://github.com/macro-inc/macro/pull/13146), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

On phones and tablets the agent model selector (MACRO-7283) didn't open and close reliably. After its sheet (opened from the card's model name or Models) closed by any route (a backdrop tap, a swipe, or picking a model), the card came back over the composer, closed but still on screen. It took focus and ignored taps outside it. Only a tap on the trigger cleared it. This happened on every sheet close, with real taps in iOS Safari on iPhone and iPad simulators and in Chromium.

## Fix

The touch selector shows a Kobalte popover card. When the sheet opens, the card is replaced by it. The card was wrapped in our own `<Show when={!sheetPresent()}>`, so opening the sheet removed the card from the DOM in the same update that set the popover's `open` to false. Kobalte's presence then measured the detached node's `animation-name` as `""` rather than `none`, decided the card was still animating out, and stayed in `hiding`. A detached node never fires `animationend`, so it never left that state. When the sheet went away, the Show mounted the card again. Kobalte still thought it was present, so it rendered it, closed but visible.

```
before: open sheet ─► Show removes card ─► presence sees close on detached node ─► "hiding" forever
        close sheet ─► Show remounts card ─► presence still present ─► closed card on screen
after:  forceMount; <Show when={nav.open() && !sheetPresent()}> owns mounting, presence never decides
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/browser-test/model-selector.touch.browser.e2e.ts`
- `apps/web/src/features/agents-view/browser-test/new-conversation.tsx`
- `apps/web/src/features/agents-view/browser-test/playwright.config.ts`

## Prior art

_not recorded_
