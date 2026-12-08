---
pr: 14558
title: "fix(email): keep restored rows through list handoffs"
date: 2026-12-07
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/email-restore-rows.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/harness.tsx"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/runtime.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/vite.config.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(email): keep restored rows through list handoffs

[#14558](https://github.com/macro-inc/macro/pull/14558), not merged.

## Symptom

An email returned after Undo, disappeared briefly, then returned again. It happened both in an already mounted list and when Mail opened after Undo in a directly opened thread.

## Root cause

The local projection accepted an old server baseline that had never included the newly restored row once a fresh page finished persisting. In the opposite direction, the stale-server protection required a completed local projection: on first mount, a page fetched before restore could replace a cached page that already showed the restored email.

## Fix

Merge newly returned restored email keys into the local projection without replacing earlier local restores or exclusions. Keep previously shown restored emails across successive server-page replacements under the same input and cache generation, and include them in the next local evaluation. Track the raw server baseline separately so releasing a restore hold cannot invalidate a completed local decision. A coherent local evaluation still decides membership, including genuine removals. Retained server rows never supply cache restore fields, while local pagination keeps ownership of its loading and error state. Other entity lists and cache worker scheduling are unchanged.

## How it was found

Fixture-only browser rechecks recorded row membership, scroll position, server responses and cache operations. Deterministic state-transition tests reproduced both handoff directions before the change. Independent review also reproduced a simultaneous-Undo case that replaced an earlier local restore and reintroduced an excluded server row; the selective merge closes that case.

## Prevention

The list-query regressions block evaluation across persistence and across first mount, verify continuous restored membership, preserve unrelated removals/new-page ordering, and then verify a later coherent negative evaluation removes the row. Simultaneous restores retain local exclusions, and mixed-source rows remain ineligible as cache restore snapshots, including an older incomplete projection held for another pending Undo. An N/2N call-site regression bounds reads to the same visible window. The backend-free browser harness records every DOM membership transition with the real cache worker. The recording continues through completed local settlement, including final ordering and cache errors. Successive-page regressions cover positive, negative, and incomplete cache answers plus hold release; mixed-row pagination keeps background failures non-blocking. Existing restore and stale-server regressions remain required.

## Prior art

- [#13290](https://github.com/macro-inc/macro/pull/13290): protect restored membership from older server pages; preserve current negative cache decisions.
- [#13331](https://github.com/macro-inc/macro/pull/13331): release only captured Trash holds after restore enqueue and defer Trash revalidation to restore.
- [#13690](https://github.com/macro-inc/macro/pull/13690): server-only rows cannot supply cache restore predictions; preserve confirmed generation and ownership checks.
- [#13682](https://github.com/macro-inc/macro/pull/13682): keep pending restored inbox rows not done, while respecting subsequent Done.
