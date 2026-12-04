---
pr: 13173
title: "fix(search): fade the Searching line back when the answer lands as it appears"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/views/browser-test/playwright.config.ts"
  - "apps/web/src/features/command/views/browser-test/searching-line.browser.e2e.ts"
  - "apps/web/src/features/command/views/browser-test/searching-line.html"
  - "apps/web/src/features/command/views/browser-test/searching-line.tsx"
  - "apps/web/src/features/command/views/command-results.test.tsx"
  - "apps/web/src/features/command/views/command-results.tsx"
  - "apps/web/src/features/command/views/searching-line.ts"
  - "apps/web/src/lib/core/util/steady-flag.test.ts"
  - "apps/web/src/lib/core/util/steady-flag.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): fade the Searching line back when the answer lands as it appears

[#13173](https://github.com/macro-inc/macro/pull/13173), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Command-K and phone name search show **Searching…** under rows already listed while a slower source is still searching. The line appears once a search has run 300 ms and then stays at least 500 ms, so it never flashes. When the answer lands just after the line appears, that hold keeps it up for most of half a second under a list that is already complete.

Measured on dev's deployed build in Command-K, on the first search for a word, with never-pausing logpoints on the status timer:
- The line appeared in 4 of 10 such searches.
- In 3 of them the answer landed 32, 38 and 85 ms after the line appeared, and the line stayed 416–468 ms longer.
- The fourth was a genuinely slow search (the answer came 345 ms after the line) and held as intended.
- After returning to the tab, where this was first seen, the line no longer appears in 24 runs: the search now answers inside the 300 ms delay.

## Fix

- `createSteadyFlag` (`lib/core/util/steady-flag.ts`) takes an optional `opening` check, off by default, read untracked. When `source` turns off while `opening()` says the status is still fading in, the flag turns off at once instead of holding, so the next search waits out the delay again rather than bringing the line straight back.
- `features/command/views/searching-line.ts` holds what Command-K and phone search share:
  - It fades the line in with the Web Animations API and notes when the fade's first frame has laid the line out, from a `ResizeObserver` on the line. Its first report comes in that frame after style, layout and frame callbacks, just before paint, so a slow first frame doesn't make the fade look older than it is.
  - One check, "still fading in" (no first frame yet, or less than 150 ms since it), decides both the flag's opening and the line's own fade back, so they can't disagree whichever runs first. A hidden tab counts as opening too, as the line goes at once there. Under reduced motion or without the Web Animations API, only a hidden tab does.
  - When the search answers while the line is still fading in, it turns the fade around at once, or removes a line not yet painted. That covers rows listed after the flag turned on and a busy thread either side of the fade's first frame, and it doesn't depend on when the flag's own drop runs.
  - Neither the time `animate()` was called, the start of its first frame, nor the animation's own state would do. A busy thread can hold off the first frame, or slow it, past the fade's length. Chromium also plays the fade on the compositor from that frame, while a busy main thread still reports it not started.
  - An answer in a hidden tab removes the line rather than turning its fade, which could wait on frames the tab never runs.
  - It reports `present` until a fade back ends, so Command-K's 28 px stays until the line is gone.
- Details the browser behaves differently on:
  - The fade starts in a microtask after the line's `ref`. Solid calls the ref while the element still belongs to the template it was cloned from, whose timeline never advances, so a fade started there never plays and reversing it throws.
  - A running fade is turned around with `updatePlaybackRate`. `reverse()` on a fade that has not advanced yet jumps to its far end and plays back from fully shown.
  - A finished fade is played back with `reverse()`, because a new rate does not resume it in Chromium.
  - The direction is tracked in the helper, because `playbackRate` reports the old rate until the next frame. A replaced fade's finish never removes a newer line.

## How it was found

_not recorded_

## Prevention

- **`steady-flag.test.ts`** (fake timers):
  - an answer while `opening()` holds turns the flag off at once;
  - an answer once it no longer holds keeps the hold, read at the answer;
  - a gap while opening doesn't drop the flag;
  - a quick answer still never shows it.
- **`command-results.test.tsx`** (jsdom, fake timers, a fake `Animation` with Chromium's two quirks above, a fake `ResizeObserver` for the first frame, and a separately delayable main-thread start):
  - an answer 40 ms into the fade removes the line 40 ms later, keeping the 28 px until then;
  - an answer the moment the line appears never shows it;
  - an answer just past the fade holds the line and then removes it at once;
  - an answer right after rows listed late brought the line in fades it back;
  - an answer that lands before a late first frame, after the fade's length in wall time, removes the line;
  - an answer after the fade ran on screen holds the line, though the main thread has not yet seen it start;
  - the next search after a fade back waits out the delay again, for a line not yet painted and for one that was;
  - an answer in a hidden tab removes the line at once, and the next search waits out the delay again whichever effect runs first;
  - a search changing in a hidden tab removes a line fading back out at once;
  - a fade turned back and then forward again by a search that beat the flag's drop is timed from where it had got back to: an answer before it has faded in again fades it back, and one after holds it;
  - no line under rows the answer brought;
  - the line comes back with its rows;
  - the full hold applies without the Web Animations API.
- **`features/command/views/browser-test/`** (Chromium, real `CommandResults` over the app's styles):
  - an answer while the line fades in fades it back over several frames, below full opacity, and closes its space;
  - an answer as it appears never shows it;
  - a busy thread after the answer never lets it fade in fully;
  - a busy thread as the line appears, holding off the fade's first frame past its length, never lets it fade in after the answer;
  - a first frame slowed past the fade's length by its own work never lets it fade in after the answer;
  - a busy thread right after the fade's first frame, ending with the answer, keeps the faded-in line for its hold;
  - a slow search's line fades in fully and stays half a second.

  jsdom has no Web Animations API, so only this suite exercises the real fades. Run it from `apps/web` with `bunx playwright test --config src/features/command/views/browser-test/playwright.config.ts`, under `tests/view-parity/isolated-network.sh ""` on machines whose network interfaces change.

## Prior art

_not recorded_
