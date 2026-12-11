---
pr: 895
title: "fix(email): show shared-inbox copy after CRM sharing stops and ask to share in the app"
date: 2026-12-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx"
  - "apps/web/src/features/crm/views/email-policy-pages.test.tsx"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/features/inbox/ShareInboxConflictDialog.tsx"
  - "apps/web/src/lib/core/email-link/share-conflict.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "postmortems/2026/2026-12-11-pr895-show-shared-inbox-copy-after-crm-sharing-stops-and-ask-to-share-in-the-app.md"
severity: user-facing
source: written
---

# fix(email): show shared-inbox copy after CRM sharing stops and ask to share in the app

[#895](https://github.com/macro-inc/macro-internal/pull/895).

## Symptom

After a team admin stopped sharing a promoted shared inbox in Settings → CRM, the "Email sharing stopped" page talked about the admin's own mailbox: "Your email contribution", "the companies and people only your mailbox added", "Your inbox stays connected". When a second person connected a mailbox someone else already had, the web inbox-link callback showed "Share this inbox?" on a blank gray page instead of in the app.

## Root cause

The stopped page was written for a member's own mailbox and never read the policy's owner kind, which already says `shared` for a promoted shared inbox. The callback route renders no app chrome, and it kept the share confirmation in its own component, so the dialog sat on an empty page. Every other outcome hands off to the layout the person left and reports there, and the native add-inbox flow already asks through the app-root dialog.

## Fix

The stopped page picks shared-inbox copy when `owner_kind` is `shared`. On a shared-inbox conflict, the callback hands off like its other outcomes and raises `requestShareInboxConfirmation`, which the app-root dialog renders. Share runs after the callback has unmounted: it finishes the link with `forceShare`, announces the result, records its outcome on its own interaction span, and toasts if the request throws.

## How it was found

A dev walk of shared inboxes in CRM: an admin stopped sharing one, and a second person connected an inbox another person already had.

## Prevention

Unit tests render the stopped page for a shared inbox and a member mailbox, and drive the callback through a conflict, then Share after the hand-off and a Share that throws. The new ones fail on main.

## Prior art

- [#12723](https://github.com/macro-inc/macro/pull/12723) (`postmortems/2026/2026-12-01-pr12723-return-failed-inbox-connects-to-the-app.md`): every connect outcome returns to the view that started it; the conflict was the one outcome still held on the callback page.
- [#8967](https://github.com/macro-inc/macro/pull/8967) (`postmortems/2026/2026-10-30-pr8967-stop-showing-aliases-as-inboxes-and-report-every.md`): every connect outcome is reported, so Share after the hand-off still announces its result.
- [#11598](https://github.com/macro-inc/macro/pull/11598) (`postmortems/2026/2026-11-20-pr11598-show-the-share-dialog-only-for-real-share.md`): only the shared-inbox tag opens the share dialog; that gate is kept.
- [#11412](https://github.com/macro-inc/macro/pull/11412) (`postmortems/2026/2026-11-19-pr11412-connect-an-outlook-inbox-another-account-holds.md`): Share is a real server write and needs its own error handling.
- [#476](https://github.com/macro-inc/macro-internal/pull/476) (`postmortems/2026/2026-12-09-pr476-fix-sharing-rule-format-parse-errors-and-stopping-state.md`) and [#520](https://github.com/macro-inc/macro-internal/pull/520) (`postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md`): the stop flow and its result page are a separate path; check them for each owner kind.
