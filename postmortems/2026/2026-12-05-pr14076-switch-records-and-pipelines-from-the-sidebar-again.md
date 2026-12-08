---
pr: 14076
title: "fix(crm): switch records and pipelines from the sidebar again"
date: 2026-12-05
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/features/crm/workspace-adapter.test.ts"
severity: user-facing
source: written
---

# fix(crm): switch records and pipelines from the sidebar again

[#14076](https://github.com/macro-inc/macro/pull/14076), merged 2026-12-05.

## Symptom

Clicking People, Companies, or another pipeline in the Customers sidebar left
the list and URL unchanged and threw `RangeError: Maximum call stack size
exceeded`. Opening a newly created record whose route changes the workspace tab
(such as creating a contact while on Companies, or a company while on People)
failed with the same stack overflow, leaving the list visible instead of
showing the new record.

## Root cause

In `apps/web/src/features/crm/workspace-adapter.tsx`, [#13448](https://github.com/macro-inc/macro/pull/13448)
simplified `const soupView = { ...state.context, ...filters.state }` to
`const soupView = state.context`. Because `soupView` and `state.context` became
the same object reference, `state.context.setActiveTab = wrappedSetActiveTab`
overwrote `soupView.setActiveTab` in place. Every later call through
`setActiveTab` or the `route.tab` sync effect invoked `soupView.setActiveTab`,
recursing into `wrappedSetActiveTab` until the stack overflowed.

## Fix

Capture the underlying Soup tab setter before wrapping it, call that unwrapped
setter in the initial sync, the `route.tab` effect, and the route-syncing
wrapper, and pass a separate context object to `SoupViewStateProvider` instead
of mutating `state.context` in place.

## How it was found

A user report showed switching between Companies and People stuck and a new
contact failing to open from Companies. Reproducing on a fresh Customers load
surfaced `RangeError: Maximum call stack size exceeded` in `setActiveTab`,
which traced to the `state.context` aliasing introduced in [#13448](https://github.com/macro-inc/macro/pull/13448).

## Prevention

Added `apps/web/src/features/crm/workspace-adapter.test.ts` covering fresh-load
Companies, People, and pipeline switching through both `workspace.context` and
`workspace.state.context`, plus route-driven tab transitions. All cases fail
with `RangeError: Maximum call stack size exceeded` against the aliased setter.

## Prior art

- [#9506](https://github.com/macro-inc/macro/pull/9506) wrapped `fetch` without
  capturing the original reference, causing the same self-recursion stack
  overflow until the base function was bound before overriding.
- [#8077](https://github.com/macro-inc/macro/pull/8077) added CRM tab URL
  search synchronization in `workspace-adapter.tsx`.
- [#8344](https://github.com/macro-inc/macro/pull/8344) added child routes for
  CRM records and pipelines driven through `route.tab`.
