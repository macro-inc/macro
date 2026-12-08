---
pr: 14912
title: "fix(analytics): stop loading Google tags in native apps"
date: 2026-12-08
area: "analytics"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/analytics.test.ts"
  - "apps/web/src/lib/analytics/analytics.ts"
severity: user-facing
source: written
---

# fix(analytics): stop loading Google tags in native apps

[#14912](https://github.com/macro-inc/macro/pull/14912).

## Symptom

On iOS, WebContent memory grew with every view a user opened and closed by a
click, and never came back down, which feeds the WebContent memory kills.
After opening and closing 12 channels the JS heap held about 4,060 div
wrappers against 309 in the document.

## Root cause

Google Tag Manager, loaded by `initializeGoogleAnalytics` on every platform,
pushes each click onto `window.dataLayer` as a `gtm.click` event carrying
`gtm.element`, the clicked node. `dataLayer` is never trimmed, so each closed
view's detached DOM tree, and the Solid owners, closures and stores it
reaches, stayed alive for the session: about 2.6 MB of JS heap per channel,
plus native DOM memory.

## Fix

Gate Google tags (the gtag script and GTM, which share `dataLayer`) on
`!isTauri()` in `analytics.ts`, as the Meta pixel already is, and skip every
`gtag` call there. The native apps have no ad clicks for them to attribute.
PostHog keeps running. Web is unchanged.

## How it was found

Heap snapshots after forced GC on an iOS Simulator running a production build:
deleting the element references in `dataLayer` and collecting again dropped the
JS heap from 298 to 267 MB and the div wrappers from 4,061 to 936.

## Prevention

`apps/web/src/lib/analytics/analytics.test.ts` checks that iOS, Android and
desktop load no Google tag script and never call `gtag`, with `gtag`
undefined, while PostHog identify, events and page views still go out, and
that web still loads the tags.

## Prior art

- [#7118](https://github.com/macro-inc/macro/pull/7118): the Meta pixel was
  gated with `!isTauri()` in the same file; this reuses that gate and test shape.
- [#6889](https://github.com/macro-inc/macro/pull/6889) and
  [#9034](https://github.com/macro-inc/macro/pull/9034): a long-lived global
  (the query cache) holding closures kept detached DOM and Solid owners alive;
  the fix removed the reference instead of trimming after the fact.
