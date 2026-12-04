---
pr: 6994
title: "fix(agent-changes): let the split router keep the changes viewer state"
date: 2026-09-25
area: "agent-changes"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-routes.ts"
  - "apps/web/src/components/app/split-layout/tests/app-route-search.test.ts"
  - "apps/web/src/features/agent-changes/core/url-state.ts"
  - "apps/web/src/features/agent-changes/url-diff-state.ts"
severity: user-facing
source: backfilled
---

# fix(agent-changes): let the split router keep the changes viewer state

[#6994](https://github.com/macro-inc/macro/pull/6994), merged 2026-09-25.

## Symptom

The Changes pane on agent sessions could not be opened at all. Clicking the **Changes** toggle did nothing, and its file-tree sidebar (`nav[aria-label="Changed files"]`) was therefore unreachable.

The viewer persists its pane state in a bare `diff` query key (`?diff=<session-id>:<layout>:<style>`) via `createUrlDiffState`. Since the standalone split router landed (#6728), `encodeSplitRouterLocation` keeps only globally owned search keys plus each route's declared `externalSearch`. `diff` was neither, so every write was stripped before it reached the URL — the layout never left its `agent-only` default, and an inbound `?diff=…` link was silently dropped too.

## Root cause

_not recorded_

## Fix

Declare `diff` as a globally owned search key and export it as `DIFF_SEARCH_PARAM` so the route manifest and the reader/writer share one constant.

Global ownership is the right scope rather than a per-route declaration:

- The codec keys its entries by **host** (`session-1:split:unified,session-2:changes-only:split`), not by pane, so a route-local key would drop a neighbouring pane's entry on the next commit — `externalSearch` keys are discarded on commits because `preserveExternalSearch: false`.
- The agent block mounts under many routes (`/agents/:id`, `/coders/:id`, `/agent/:id`, legacy content, inbox preview), and `router.updateSearch` throws for any route that does not own a namespace, so migrating to namespaced `createSearchParams` would break those hosts.

This also restores the URL contract already documented in `docs/AGENT_GUIDE/ai-chat.md` (reload and Back/Forward restore the pane).

## How it was found

_not recorded_

## Prevention

New `app-route-search.test.ts` round-trips `decodeSplitRouterLocation` → `serializeSplitRouterLocation` against the real app manifest. It asserts the viewer state survives on `/agents/:id`, `/coders/:id` and `/agent/:id` both inbound and after a layout commit, that a neighbouring pane's entry survives when one pane navigates away, and that an unowned key is still dropped. 4 of its 5 assertions fail without the fix.

Verified in a browser on the running stack:

- `/app/debug/agent-changes-ui` — before the fix the toggle left the URL bare and rendered no pane; after it the pane and file-tree sidebar render and the URL becomes `?diff=gallery-session:split:unified`.
- Real session `/app/agents/01a0d98a-…` — loading it with `?diff=<id>:split:unified` reported `diff param kept: false` before the fix and `true` after.
- Reload, spotlight (`changes-only`), close, and Back/Forward all restore the expected layout.

Also run: `just check` (pass), `apps/web` `bun run check` type check (pass), `src/features/agent-changes` + the new test (77 passed). The pre-existing failures in `layoutManager.test.ts` and `activity-registration.test.tsx` reproduce identically on a stashed tree, so they are unrelated.

## Prior art

_not recorded_
