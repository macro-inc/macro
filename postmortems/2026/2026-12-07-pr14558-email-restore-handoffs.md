---
pr: 14558
title: "fix(email): keep restored rows through list handoffs"
date: 2026-12-07
area: "email"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-cache-testing.md"
  - "apps/web/justfile"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/playwright.config.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/vite.config.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/email-restore-rows.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/tests/functional/mail-cache/fixtures.ts"
  - "apps/web/tests/functional/mail-cache/harness.tsx"
  - "apps/web/tests/functional/mail-cache/index.html"
  - "apps/web/tests/functional/mail-cache/runtime.ts"
  - "apps/web/tests/functional/optimistic-mutations.spec.ts"
  - "apps/web/tests/functional/vite.config.ts"
  - "checks/checks/python/web_browser_test_layout.py"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-07-pr14558-email-restore-handoffs.md"
  - "rules/ast-grep/web-no-src-browser-test.yml"
severity: user-facing
source: written
---

# fix(email): keep restored rows through list handoffs

[#14558](https://github.com/macro-inc/macro/pull/14558).

## Symptom

An email returned after Undo, disappeared briefly, then returned again. It happened both in an already mounted list and when Mail opened after Undo in a directly opened thread.

## Root cause

The local projection accepted an old server baseline that had never included the newly restored row once a fresh page finished persisting. In the opposite direction, the stale-server protection required a completed local projection: on first mount, a page fetched before restore could replace a cached page that already showed the restored email.

## Fix

Each local Mail projection owns the baseline it evaluated and the restore keys captured before its asynchronous reads. Continuations reuse that evidence; only an evaluation after server persistence can replace it. Host-returned membership decides which restored rows survive hold release, including on older hosts, while rows supplied only by the display overlay remain temporary. Server-only rows cannot supply cache restore snapshots, and pending server persistence makes the list unmaintained even while its local cursor remains usable. Other entity lists and shared cache worker scheduling are unchanged.

## How it was found

Fixture-only browser rechecks recorded row membership, scroll position, server responses and cache operations. Deterministic state-transition tests reproduced both handoff directions before the change. Independent review also reproduced a simultaneous-Undo case that replaced an earlier local restore and reintroduced an excluded server row; the selective merge closes that case.

## Prevention

The list-query regressions block evaluation across persistence and across first mount, verify continuous restored membership, preserve unrelated removals/new-page ordering, and then verify a later coherent negative evaluation removes the row. Simultaneous restores retain local exclusions, and mixed-source rows remain ineligible as cache restore snapshots, including an older incomplete projection held for another pending Undo. An N/2N call-site regression bounds reads to the same visible window. The CI-wired functional browser suite records every DOM membership transition with the real cache worker, using explicit runtime dependencies and the shared app Vite configuration. Legacy module substitutions and the source-tree browser harness are removed. The recording continues through completed local settlement, including final ordering and cache errors. Successive-page regressions cover positive, negative, and incomplete cache answers plus hold release; mixed-row pagination keeps background failures non-blocking. The async regression matrix releases holds during both filtering and record hydration, covers legacy returned versus overlay-only rows, and pages from a nonempty evaluated baseline while a newer server write is pending. Background pagination assertions await an explicit completion signal instead of a timer. Pagination regressions cover hold releases during filtering and hydration, exhausted local cursors with server pages behind a restore overlay (surfacing explicit continuation failures while keeping background catch-up non-blocking), and continuation errors after observer settlement. Existing restore and stale-server regressions remain required.

## Prior art

- [#13290](https://github.com/macro-inc/macro/pull/13290): protect restored membership from older server pages; preserve current negative cache decisions.
- [#13331](https://github.com/macro-inc/macro/pull/13331): release only captured Trash holds after restore enqueue and defer Trash revalidation to restore.
- [#13690](https://github.com/macro-inc/macro/pull/13690): server-only rows cannot supply cache restore predictions; preserve confirmed generation and ownership checks.
- [#13682](https://github.com/macro-inc/macro/pull/13682): keep pending restored inbox rows not done, while respecting subsequent Done.
