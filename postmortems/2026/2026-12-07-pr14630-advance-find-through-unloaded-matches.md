---
pr: 14630
title: "fix(channels): advance find through unloaded matches"
date: 2026-12-07
area: "channels"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/channel/Channel/channel-find-query.ts"
  - "apps/web/src/features/channel/Channel/create-channel-find-bar.ts"
  - "apps/web/src/lib/core/component/createFindBarController.ts"
  - "apps/web/src/lib/core/component/createFindBarController.test.ts"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: written
---

# fix(channels): advance find through unloaded matches

[#14630](https://github.com/macro-inc/macro/pull/14630), merged 2026-12-07.

## Symptom

Enter at match 50 of a longer channel search jumped to match 1 while the next
page was still loading. Repeating Enter continued through the first page.

## Root cause

The channel source disabled backward wrapping while more pages remained but
left forward wrapping enabled. Prefetching near the boundary could not ensure
the next page arrived before navigation reached it, and the shared controller
had no pending navigation intent to consume when that page arrived.

## Fix

Disable forward wrapping until pagination ends. At the loaded boundary, a
scoped machine joins or starts the next page request and advances once when
it completes. If that request joined a background refresh without adding a
page, the channel loader requests the next page once more without cancelling
the refresh. Repeated next actions are coalesced; editing, submitting,
backward navigation, closing, and disposal cancel the pending advance.
Unrequested result updates continue to preserve the current match.

## How it was found

Code inspection and a browser reproduction using synthetic channel messages
and a deliberately held second search page: the counter moved from 50/69
to 1/69 before that page was released.

## Prevention

The existing controller suite now covers page-boundary advancement, repeated
next actions during loading, joining a refresh without page progress,
retry after unchanged results, cancellation,
and wrapping after the final page. Boundary advancement and retry cases fail
against the original controller.

## Prior art

- [#3310](https://github.com/macro-inc/macro/pull/3310): directional wrapping
  must account for unloaded pages; this was already enforced for previous.
- [#14443](https://github.com/macro-inc/macro/pull/14443): additional pages and
  other result changes preserve selection without scrolling unless an explicit
  navigation action requests movement.
