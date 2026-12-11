---
pr: 1088
title: "fix(crm): stop reloading every tab when someone loses CRM access"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-denial.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-session-host.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-session-host.test.ts"
  - "apps/web/src/lib/graphql-cache/cache-session.ts"
  - "apps/web/src/lib/graphql-cache/cache-session.test.ts"
  - "apps/web/src/lib/graphql-cache/session-generation.ts"
  - "apps/web/src/lib/graphql-cache/generation-mirror.ts"
  - "apps/web/src/lib/queries/client.ts"
  - "apps/web/src/lib/queries/persistence.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
severity: user-facing
source: written
---

# fix(crm): stop reloading every tab when someone loses CRM access

[#1088](https://github.com/macro-inc/macro-internal/pull/1088).

## Symptom

When someone lost CRM access or moved to another team, every open tab went blank and read everything again: lists refilled, open documents reloaded, live subscriptions restarted, and the shared cache store re-synced every list from page 1. Regaining access, and the cache transport recovering, did the same.

## Root cause

CRM access was the only access in the app tied to the cache session. A denial or team change made the cache owner start a new generation and clear its store, and every page treated a new generation as a new session: it cancelled all queries, pruned its saved snapshots and read everything on screen again. Documents, channels, email and tasks never do this; the server refuses the next read and the open item shows no access.

## Fix

CRM access is one plain query of `/crm/member-access` per account, read at sign-in, on Try again, on opening CRM or a record and on reconnect once the answer is half a minute old; the account last allowed in the browser opens CRM at once, as the mirrored policy did. A denial hides CRM entry points and shows no access where CRM is used; nothing cached is cleared, as for a revoked document. The page's cache session no longer knows about the CRM: it retires only on an account change and adopts any other new owner generation for the same account. The CRM retirement, its prune and persistence gate, the response header observer and the body guards are removed. The owner's clear stays for older desktop bundles until the next change removes it.

## How it was found

Scoping which CRM-only cache handling could go once the CRM followed the app's usual access pattern showed the reload cost per event (about 30 to 52 requests per tab plus a full re-sync of the shared store) and that no other entity type works that way.

## Prevention

`crm-access-denial.test.ts` runs the real query client, persistence, cache session and host, reads access allowed then denied with one read in flight, and checks that the generation stays current and that no query is cancelled or read again, nothing is pruned or cleared, and neither the store nor the owner is called; making the denial cancel queries fails it. `cache-session-host.test.ts` keeps the transport loss and recovery check and adds a replacement owner for the same account and another account. `cache-session.test.ts` covers adopting a same-account generation, a paused host serving again (and never adopting its retired generation for another account), the late first owner fence, and failed, concurrent and superseded binds.

## Prior art

- [#14001](https://github.com/macro-inc/macro/pull/14001): the same symptom from another trigger, a replacement owner after a transport loss read as a team change; its repeated loss and recovery test is kept here.
- [#12581](https://github.com/macro-inc/macro/pull/12581): extended the denial clear to team changes, which this change undoes.
- [#10848](https://github.com/macro-inc/macro/pull/10848): introduced the CRM retirement, the access header and the body guards; used as the checklist of what to remove.
- [#12023](https://github.com/macro-inc/macro/pull/12023): the owner handover checks, which still pass with only an account change retiring.
