---
pr: 8105
title: "fix(marketing): load homepage demo iframe without loading=\"lazy\""
date: 2026-10-15
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/HomepageOpenSource.tsx"
severity: user-facing
source: backfilled
---

# fix(marketing): load homepage demo iframe without loading="lazy"

[#8105](https://github.com/macro-inc/macro/pull/8105), merged 2026-10-15.

## Symptom

In Safari, the interactive sample workspace on the homepage ("One inbox for emails, agents, tasks, and messages") rendered completely unstyled: icons at their natural size, raw bullets and checkboxes.

## Root cause

WebKit ignores `history.replaceState` inside `<iframe loading="lazy">`. `@solidjs/router` calls `replaceState({ _depth })` at module load and then reads `history.state._depth`, so in Safari it throws `null is not an object (evaluating 'window.history.state._depth')` and the client app never mounts. The visitor is left with the prerendered `/demo` HTML, whose inlined `site-ui.css` is uncompiled Tailwind source, because the prerender build doesn't run the Tailwind plugin.

Reproduced in Playwright WebKit on a minimal page: in a lazy iframe, `history.replaceState({probe: 1}, '')` leaves `history.state` as `null`. An eager iframe, or Chromium either way, behaves normally.

## Fix

Drop `loading="lazy"` and set the iframe `src` from an `IntersectionObserver` once the section is within 1250px of the viewport. The demo still loads only on approach, but as a normal frame navigation. The observer also folds in the existing cream-palette `src` swap, and `onLoad` ignores the initial `about:blank` load.

## How it was found

_not recorded_

## Prevention

- Playwright WebKit and Chromium against the local dev server: the homepage iframe boots with no page errors, `history.state` is set, the full scoped stylesheet applies, sidebar icons are 14px, and `/demo` isn't requested before scrolling toward the section.
- `just check` passes.
- `bun run test` in apps/marketing: 217 passed. 8 `StoryStage.test.tsx` failures also fail on unchanged `main`.
- Not yet checked in real Safari 26.6 or on production.

## Prior art

_not recorded_
