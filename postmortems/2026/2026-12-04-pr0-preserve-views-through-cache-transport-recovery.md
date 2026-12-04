---
pr: 0
title: "fix(cache): preserve views through cache transport recovery"
date: 2026-12-04
area: "cache"
crates:
  - "apps/web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.test.ts"
severity: user-facing
source: written
---

# fix(cache): preserve views through cache transport recovery

## Symptom

Documents and Chat repeatedly remounted while the browser page itself stayed
alive. Safari's cache coordinator repeatedly restarted during the session.

## Root cause

Terminal cache failure detached the host without handing its known authority to
the network fallback. The memory owner started with a new generation and an empty
policy, which looked like a team change. Permission retirement then cleared every
query, including user info, briefly removing all authenticated routes.

## Fix

Carry the last authority into the network fallback when it belongs to the current
account. Fresh permission proofs and the replacement owner's actual authority
still enforce revocation and account changes.

## How it was found

Session telemetry showed repeated view mounts without a new frontend instance;
replay console logs showed coordinator restarts. Tracing host detachment into
permission retirement produced a failing regression test.

## Prevention

The production glue regression repeats host loss and recovery three times and
checks that active read generations survive without retiring identity. Existing
authority tests cover denials, changed teams, account switches and stale owners.

## Prior art

- [#12023](https://github.com/macro-inc/macro/pull/12023) preserved authority for
  paused hosts; terminal host detachment missed that handoff.
- [#11971](https://github.com/macro-inc/macro/pull/11971) made repeated coordinator
  failure retryable, allowing the missing handoff to recur.
- [#8472](https://github.com/macro-inc/macro/pull/8472) recovered Safari coordinator
  restarts without discarding pending writes.
