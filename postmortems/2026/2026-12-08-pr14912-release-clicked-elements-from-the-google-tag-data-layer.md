---
pr: 14912
title: "fix(analytics): release clicked elements from the Google tag data layer"
date: 2026-12-08
area: "analytics"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/dataLayerElements.test.ts"
  - "apps/web/src/lib/analytics/dataLayerElements.ts"
  - "apps/web/src/lib/analytics/providers.ts"
severity: user-facing
source: written
---

# fix(analytics): release clicked elements from the Google tag data layer

[#14912](https://github.com/macro-inc/macro/pull/14912).

## Symptom

On iOS, WebContent memory grew with every view a user opened and closed by a
click, and never came back down. That growth contributes to the WebContent
memory kills. After 12 channels were opened and closed, the JS heap held about
4,060 div wrappers against 309 in the document.

## Root cause

Google Analytics enhanced measurement in gtag.js handles every click. Form
interaction tracking pushes a `gtm.click-v2` event for any click, and outbound
and download tracking push a `gtm.linkClick` event for link clicks. Both
events go onto `window.dataLayer` with the clicked element as `gtm.element`,
and a link click also carries an `eventCallback` that closes over the element.
Nothing trims `dataLayer`, so every closed view's detached tree stayed alive
for the rest of the session, together with the Solid owners, closures and
stores that tree reaches. The Tag Manager container the app also loads is
empty and pushes none of these events.

## Fix

`releaseClickedElements` drops DOM nodes and functions from the events the tag
pushed itself (`gtm.` names). A capture-phase click, auxclick or submit
listener starts a timer, and each entry is released between three and six
seconds after it was pushed, even while clicks keep coming. By then the tag
has already copied what it needs into its own event state. Commands and
events the app queued are left untouched, because the tag may not have
handled them yet. Both tags stay loaded, and nothing they send changes.

## How it was found

Heap snapshots after forced GC on an iOS Simulator running a production
build. Deleting the element references in `dataLayer` and collecting again
dropped the JS heap from 298 to 267 MB and the div wrappers from 4,061 to
936. A harness page that loads the app's real tag containers then traced the
`dataLayer` entries to gtag's enhanced measurement. In that harness, 24
clicked and closed views stayed alive in Chromium and WebKit without the fix,
and one stayed alive with it: the tag keeps the last element in its own
state.

## Prevention

`dataLayerElements.test.ts` covers the release, the entries it must leave
alone, and the settle timing.

## Prior art

- [#6889](https://github.com/macro-inc/macro/pull/6889) and
  [#9034](https://github.com/macro-inc/macro/pull/9034): a long-lived global
  (the query cache) holding closures kept detached DOM and Solid owners alive.
- [#7118](https://github.com/macro-inc/macro/pull/7118): the Meta pixel was
  gated off in native apps in the same analytics module.
