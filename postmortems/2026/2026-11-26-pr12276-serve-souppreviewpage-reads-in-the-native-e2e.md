---
pr: 12276
title: "fix(desktop): serve SoupPreviewPage reads in the native E2E fixture"
date: 2026-11-26
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/fixtures/server.ts"
severity: internal
source: backfilled
---

# fix(desktop): serve SoupPreviewPage reads in the native E2E fixture

[#12276](https://github.com/macro-inc/macro/pull/12276), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-41: Linux E2E smoke and full fail: fixture server has no SoupPreviewPage GraphQL operation

## Fix

Preview lists (quick-access skills, snippets, initiatives, recently viewed) now read through `SoupPreviewPage`, which the native E2E fixture server did not handle. The fixture now answers it with an empty page (the fixture user owns and has viewed nothing) and refuses previews that ask for a Mail view; tests and the harness README cover this.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/e2e-soup-preview-page/evidence/after-smoke.log` and `after-full.log` (+ `after-*/requests.json`, `after-unit-focused.log`). The fixture now serves all 11 `SoupPreviewPage` reads with no errors, and smoke and full get past this failure. Both now pass the Email and Tasks steps, including the four `PASS:` lines for the real UI, metadata pages and header checks. Both still exit 1 at a later step that this PR does not touch. The Calendar header check waits for `button[aria-label="Search events"]`, which the Calendar redesign (#11964) removed, so that check needs its own fix. That later run also hits fixture reads that aren't implemented yet (`GroupSoup`, `/scheduled-action/suggestions`, `/calendar/scheduling/settings`, `/auth/link/email/providers`).
- **Checks:** `just check`, `bun test tests/native/fixtures` (50 pass; 1 fail, `matrix fixtures validate against the production backfill selections`, which fails the same way on unmodified main: `GraphqlSoupChannel.autoJoinTeam`), `native:e2e:smoke`, `native:e2e`

## Prior art

_not recorded_
