---
pr: 8099
title: "fix(navigation): derive rail selection from the active split"
date: 2026-10-15
area: "navigation"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/list-nav.test.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
  - "apps/web/src/lib/split-router/router/create-router.ts"
  - "apps/web/src/lib/split-router/router/pane-list.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(navigation): derive rail selection from the active split

[#8099](https://github.com/macro-inc/macro/pull/8099), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

The app rail calculated selection from three competing sources: active split content, a URL-segment fallback, and a global optimistic press. Each button also deferred navigation through an animation frame and timer, assuming navigation completed synchronously.

A rapid **Home → press Agents → press Home** could still navigate to Agents: the Home press was discarded because Home remained visible. Split-router guards and route preloads make that stale-content check incorrect.

## Fix

- Derive the rail highlight only from the active split's router-backed content, retaining nested workspace and Agents detail matching.
- Remove global optimistic selection and delayed navigation so split-router owns supersession and cancellation.
- Expose entry-preserving cancellation from split-router. Pressing an already-selected workspace cancels pending navigation without resetting filters, nested details, conversation selection, history, or entry-owned state.
- Track provisional new panes by source so an ordinary rail press also cancels an older Shift-open still preloading from the same split, without cancelling other splits' work.
- Cover rapid presses, deferred preloads and guards, calendar, nested details, entry identity, browser history, split focus, and independent pane navigation using a real in-memory split-router.
- Document the selection behavior in `docs/agent-guide/navigation.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/sidebar-next/list-nav.test.tsx`

## Prior art

_not recorded_
