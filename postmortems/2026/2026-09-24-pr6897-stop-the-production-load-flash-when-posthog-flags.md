---
pr: 6897
title: "fix(web): stop the production load flash when PostHog flags arrive"
date: 2026-09-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/posthog.test.tsx"
  - "apps/web/src/lib/analytics/posthog.tsx"
severity: user-facing
source: backfilled
---

# fix(web): stop the production load flash when PostHog flags arrive

[#6897](https://github.com/macro-inc/macro/pull/6897), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

`enable-new-app-views` is 100% rolled out in PostHog. In dev it is forced on before first render (`default: DEV_MODE_ENV || undefined`). In prod it waits for PostHog, which answers after first paint. So prod renders the app once with the flag loading, then swaps the flagged subtrees when the flags arrive.

This release made that swap visible. The split router migration (#6728 and follow-ups) turned the views behind `NewAppView` (Inbox, Channels, Tasks, Drive, Mail) into `lazy()` imports. The previous release imported them statically. The flag flip now mounts a view whose chunk hasn't loaded. That suspends the panel's `<Suspense fallback={<ContentLoading />}>` (#6815), which shows its spinner immediately and replaces the painted UI until the chunk arrives.

## Fix

`PosthogProvider` applies flag updates inside `startTransition`. Suspense boundaries that were already showing content keep showing it until the flagged UI is ready. Then the new UI commits in one step. This fixes the whole class (any flag that swaps in a lazy or data-loading subtree), not only the five routes.

## How it was found

_not recorded_

## Prevention

- Repro: locally I simulated prod flag timing (flags ignore dev defaults, PostHog "answers" 1.5s after load with `enable-new-app-views` on) and recorded the DOM timeline and a screencast with the cache disabled. That instrumentation is not committed.
- Before, the timeline shows `rail=2 split=1 spinner=1` right after the flags land, with the spinner up for about 1.5s. After, the rail and content land in one mutation, and the spinner never appears on `/app/inbox` or `/app/channels`.
- Dev behavior (flag on at first render) is unchanged.
- Test first: `posthog.test.tsx` gains a test where a flag enables a lazy view. It fails on `main` ("Suspense fallback" replaces painted content) and passes with the fix. The existing tests now wait for the transition to commit.
- `vitest` on `src/lib/analytics` and `src/components/app/split-layout` passes (158 tests). `just check` and `tsc --noEmit` pass.

Before (simulated prod flags, cold cache):
[prod_flag_load_flash_before_fix.mp4](https://cursor.com/agents/bc-82d2aad7-ebc3-49bc-8d9e-e113628e46bb/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fprod_flag_load_flash_before_fix.mp4)

After:
[prod_flag_load_no_flash_after_fix.mp4](https://cursor.com/agents/bc-82d2aad7-ebc3-49bc-8d9e-e113628e46bb/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fprod_flag_load_no_flash_after_fix.mp4)

## Prior art

_not recorded_
