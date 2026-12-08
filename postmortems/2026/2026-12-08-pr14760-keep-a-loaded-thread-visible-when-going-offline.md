---
pr: 14760
title: "fix(email): keep a loaded thread visible when going offline"
date: 2026-12-08
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.test.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): keep a loaded thread visible when going offline

[#14760](https://github.com/macro-inc/macro/pull/14760).

## Symptom

An open received email could switch to a load error when the browser went
offline, unmounting its reply composer and interrupting Send.

## Root cause

A slow cache identity lookup falls back to an unpersisted network read.
When the lookup later confirms the same server ID, its request policy and
persistence context change. The infinite query treats that as a new query;
unconditional previous-data clearing discarded pages already on screen.
An offline replacement read then failed with no data left to render.

## Fix

Retain previous pages only when the last successful response matches the
current route and canonical-ID generation. Navigating away or changing
canonical ID starts a new generation and clears data, even if an intermediate
thread returned mappable data with an error. Typed access and missing-thread
errors remain exposed to the existing load gate, which prioritizes them over
retained content.

## How it was found

A browser trace showed an offline send losing its thread. Holding identity
resolution until after going offline reproduced the same unmount locally.

## Prevention

A regression loads two pages while identity is held, releases that lookup,
and then fails the replacement read. It checks retained pages and transport,
access-denial, and missing-thread errors. All three cases fail without the fix.
A second regression checks an A-to-B-to-A route reuse where B returns mappable
data alongside a GraphQL error and fails before the fix.
Existing navigation coverage verifies that another thread clears prior data.
The controlled browser case passed ten runs across both providers; a typed
access denial still removed the composer and showed the access-error view.

## Prior art

- [#11963](https://github.com/macro-inc/macro/pull/11963): identity lookup fallback prevents a stalled cache from blocking a server thread.
- [#13207](https://github.com/macro-inc/macro/pull/13207): same-thread refreshes preserve the mounted composer.
- [#14001](https://github.com/macro-inc/macro/pull/14001): transport recovery preserves views without inventing an account change.
- [#10848](https://github.com/macro-inc/macro/pull/10848): authority changes retire previously authorized snapshots.
- [#5971](https://github.com/macro-inc/macro/pull/5971): structural access errors outrank retained content.
