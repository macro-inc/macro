---
pr: 1177
title: "fix(crm): keep focus, close the host on Review, and leave colleagues out of the share picker's search"
date: 2026-12-12
area: "crm"
crates:
  - "apps/web"
  - "crm_core"
paths:
  - "apps/web/src/features/crm/components/dialog-escape.tsx"
  - "apps/web/src/features/crm/core/email-share-picker.ts"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/email-share-dialog.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-multi-inbox.spec.ts"
  - "crates/databases/crm/core/src/email_correspondents.rs"
  - "crates/databases/crm/core/src/service/email_policy_api.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1177-keep-focus-close-the-host-on-review-and-leave-colleagues-out.md"
severity: user-facing
source: written
---

# fix(crm): keep focus, close the host on Review, and leave colleagues out of the share picker's search

[#1177](https://github.com/macro-inc/macro-internal/pull/1177), opened 2026-12-12.

## Symptom

In the selective email sharing flow, still behind its flag:

- On desktop, **Cancel** in **Share your email with CRM**, opened by **Change** in a company's **Email contribution settings**, left focus on `document.body`. The settings dialog under it stayed open. Escape did return focus to **Change**.
- Searching in **Choose what to share** listed the member's own company under **More from your mail**, with colleagues as rows to tick. Ticking the company was refused as the member's own company.
- On a phone, **Review** opened Blocked domains in the Settings sheet over the **Email contribution settings** sheet, which stayed open. The first tap on Settings' close button closed the sheet underneath instead.

## Root cause

- The share dialog opens from a signal with no Kobalte trigger, so a close restores focus to nothing. `DialogEscape` returned focus only after an Escape it handled.
- **More from your mail** comes from Mail's shared people search. It knows nothing of the rule the correspondents read applies (leave out the mailbox's own domain and the team's mailbox domains, personal providers aside). The picker filtered only blocked domains and the member's own address.
- **Review** closed only the share dialog. On a phone, Settings is a sheet mounted at the app root, outside the CRM sheets' stack. A sheet left open beneath it takes a tap inside Settings as an outside tap and closes instead.

## Fix

- `DialogEscape` gains `restoreFocus`, which returns focus to the opener after any close on desktop. The share dialog uses it for every exit except **Review**.
- **Review** calls a new `onReviewBlocked` on the settings props, and `CrmEmailPrivacyDialog` closes on it, as it does for its other links that leave the dialog. Both dialogs call `DialogEscape`'s new `handOffFocus` first, so neither the wrapper nor the phone drawer (corvu restores focus unless the close-focus event is cancelled) takes focus back from Blocked domains.
- The correspondents response names the internal domains it leaves out (`internal_domains`), and the picker skips search results at or under one. **More** waits for that read rather than listing colleagues while it loads. The server builds its own exclusion set from the same function, so the personal-provider exception stays in one place.

## How it was found

A dev walk of the picker on a test mailbox, at desktop and phone sizes, after the picker shipped behind its flag.

## Prevention

- `crm-multi-inbox.spec.ts` opens the share flow from the **Email contribution settings** dialog. It asserts focus returns to **Change** after **Cancel** by mouse and keyboard. It also asserts that **Review** closes both dialogs and leaves focus on the field the stubbed Settings focuses: on desktop, at 390x844 with touch, and from the settings page where **Change** stays on screen.
- `crm-email-privacy.spec.ts` asserts the mail search leaves out colleagues at the read's internal domains, and shows nothing under **More** while the read loads.
- `email-share-picker.test.ts` and `email_correspondents/test.rs` cover the colleague check and the internal domains, including personal providers and subdomains.
- Each new browser spec and unit test fails without its fix.

## Prior art

- [#12772](https://github.com/macro-inc/macro/pull/12772) `postmortems/2026/2026-12-01-pr12772-let-any-held-merge-close-return-focus-document.md`: a trigger-less CRM dialog left focus on the body after closing. The fix returned focus after every dismissal, not only after Escape, which this change does for the share dialog.
- [#542](https://github.com/macro-inc/macro-internal/pull/542) `postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`: signal-opened dialogs need an explicit `onCloseAutoFocus` that resolves a target still on the page. This change reuses `returnFocusTo` through `DialogEscape`.
- [#605](https://github.com/macro-inc/macro-internal/pull/605) `postmortems/2026/2026-12-10-pr605-keyboard-focus-in-details-and-composer-forward-field.md`: a captured opener can be gone by close time. `returnFocusTo` skips disconnected targets, so a save that removes **Change** moves no focus.
- [#6975](https://github.com/macro-inc/macro/pull/6975) `postmortems/2026/2026-09-25-pr6975-mobile-settings-sheet-survives-menu-dismissal.md`: the phone Settings sheet and the outside-tap handling in `MobileDrawer`. The shared part of the Review defect (any feature sheet left beneath Settings) is tracked separately.
- [#11167](https://github.com/macro-inc/macro/pull/11167): refused blocking a domain that hides the member's own mailbox. That is the same own-domain rule this change applies to the picker's search.
