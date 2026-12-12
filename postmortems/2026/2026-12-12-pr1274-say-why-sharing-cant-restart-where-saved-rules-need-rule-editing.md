---
pr: 1274
title: "fix(crm): say why sharing can't restart where saved rules need rule editing"
date: 2026-12-12
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/core/email-privacy.ts"
  - "apps/web/src/features/crm/core/email-privacy.test.ts"
  - "apps/web/src/features/crm/views/email-privacy-mailboxes.tsx"
  - "apps/web/src/features/crm/views/email-share-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "apps/web/tests/functional/crm-multi-inbox.spec.ts"
  - "apps/web/tests/functional/crm-multi-inbox/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1274-say-why-sharing-cant-restart-where-saved-rules-need-rule-editing.md"
severity: user-facing
source: written
---

# fix(crm): say why sharing can't restart where saved rules need rule editing

[#1274](https://github.com/macro-inc/macro-internal/pull/1274), opened 2026-12-12.

## Symptom

In selective email sharing, still behind its flag, a mailbox that had shared by rules and then stopped could not share again where rule authoring was unavailable. Its **Share** button in Settings failed with a generic error. The primary row, multi-inbox rows, shared-inbox rows and the older view's rows were all affected. In **Share your email with CRM**, **Share all mail** was disabled with no reason given.

## Root cause

- A stop keeps the consent row at mode `selected` with its rule revision. The legacy `set_consent` with `enabled: true` is refused over that row by the `crm_email_consent_10_legacy` guard (55000, a 500 to the client). That is by design: old writes must not turn saved rules into all mail.
- The policy's `enable_all` converts selected to all, but `change_email_policy` lets only `withdraw` through without rule authoring. Authoring needs the selective gate, plus the multi-inbox gate for a non-primary mailbox, plus admin and connection for a shared inbox.
- The Settings rows that show **Share** when authoring is unavailable still sent `set_consent` without looking at the mailbox's mode. #1264 moved the share dialog to `enable_all` and disabled it here, but gave no reason.

## Fix

- `rulesKeepSharingOff` (`core/email-privacy.ts`) is true for a mailbox that is off, in mode `selected`, and can't be authored.
- Settings drops **Share** for such a mailbox and shows "Saved rules keep sharing off until rule editing is available" as its status. A mailbox that can't be enabled for other reasons, whose stop is in flight, or whose policy read failed keeps its existing status.
- The share dialog shows the same reason under its options.
- Precedent rules out a server path: the design requires the legacy guard, and the existing copy for unavailable authoring offers only inspecting and stopping.

## How it was found

The review of #1264 traced every control that still sends `set_consent` over a stopped selected mailbox. Each one appears only when rule authoring is unavailable, where `enable_all` is refused too.

## Prevention

- `crm-email-privacy.spec.ts` covers the dialog's reason and the selective primary and multi-inbox rows with rule authoring unavailable (`author=0`, `mailboxes=keptOff`). `crm-multi-inbox.spec.ts` covers the older view's rows and shared inboxes (`keptOff=1`). Each failed before the change.
- The privacy fixture's legacy switch now refuses `set_consent` for any mailbox in mode `selected`, as the server does.
- The multi-inbox fixture's unenrolled shared inbox was in mode `selected` while off, yet its spec shared it through the legacy switch, a success the server never allows. It now reads as mode `all`, as a mailbox without rules does.

## Prior art

- [#1264](https://github.com/macro-inc/macro-internal/pull/1264) `postmortems/2026/2026-12-12-pr1264-share-all-mail-after-a-stop-with-rules-kept-through-the-policys-enable-all.md`: the same refusal from the share dialog. It moved the dialog to `enable_all` and left these Settings controls, which only appear without rule authoring.
- [#1256](https://github.com/macro-inc/macro-internal/pull/1256) `postmortems/2026/2026-12-12-pr1256-preselect-choose-what-to-share-when-sharing-is-off-with-rules-saved.md`: step one's default for the off-with-rules state this change explains.
- [#520](https://github.com/macro-inc/macro-internal/pull/520) `postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md`: the stop flow that keeps the policy's mode and rules.
