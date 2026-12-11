---
pr: 909
title: "fix(crm): focus Back when sharing stops, and keep a stopping row on Stopping…"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/primitives/email-policy-settings.ts"
  - "apps/web/src/features/crm/views/email-privacy-mailboxes.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/tests/functional/crm-multi-inbox.spec.ts"
  - "apps/web/tests/functional/crm-multi-inbox/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr909-focus-back-when-sharing-stops-and-keep-a-stopping-row-on-stopping.md"
severity: user-facing
source: written
---

# fix(crm): focus Back when sharing stops, and keep a stopping row on Stopping…

[#909](https://github.com/macro-inc/macro-internal/pull/909).

## Symptom

In Settings → CRM with selective sharing, pressing Enter on Stop sharing, whether on a mailbox row or on a mailbox's own page, left keyboard focus on the page body. When the "Email sharing stopped" page opened with no removal question, focus stayed there. A mailbox or shared inbox row kept reading Stop sharing during a save that takes several seconds on dev, and turned to Sharing off before the stopped page opened, so the stop looked like it had finished in place.

## Root cause

The Stop button disables while it saves, and Chromium moves focus off a disabled control to the body. Back on the stopped page took focus only as the return target of a closing removal question, so a stop with nothing to remove never gave it focus. The policy settings recorded that a stop was running but not which mailbox, so a list row couldn't tell that it was the one stopping. A list refresh during the save then showed the server's new state, sharing off, while the save was still waiting to answer.

## Fix

The view that owns the stopped page marks a stop as wanting focus. The first Back that actually connects after that takes focus, unless the removal question is open or the person has moved focus to something else meanwhile. `beginStop` records the stopping mailbox's link, and the mailbox and shared inbox rows read Stopping sharing… with a Stopping… button until the stop settles. The section wording and the primary row in the single-row layout follow the same record.

## How it was found

A dev check of stopping sharing from a mailbox list row, on desktop and phone, using the keyboard and timing the save.

## Prevention

Browser specs in the multi-inbox suite each fail without their part of the fix:
- focus lands on Back after a keyboard stop from a row and from the page's own Stop;
- focus stays where the person moved it while a held stop saved;
- rows keep Stopping… and the section keeps its stop wording through a list refresh mid-save, in the selective and legacy views;
- stopping a shared inbox leaves the single-row layout's primary row alone.

## Prior art

- [#901](https://github.com/macro-inc/macro-internal/pull/901) (`postmortems/2026/2026-12-11-pr901-stop-sharing-from-a-mailbox-row-through-its-stopped-page.md`): routed every stop through the stopped page and made its Back the focus target; this completes that path for a stop that asks nothing.
- [#476](https://github.com/macro-inc/macro-internal/pull/476) (`postmortems/2026/2026-12-09-pr476-fix-sharing-rule-format-parse-errors-and-stopping-state.md`): added the stopping state so a mid-save refresh can't flip the page early; list rows needed the same, keyed by mailbox.
- [#520](https://github.com/macro-inc/macro-internal/pull/520) (`postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md`): the stop is its own write path, and what shows during it keys off the stopping state.
- [#588](https://github.com/macro-inc/macro-internal/pull/588) (`postmortems/2026/2026-12-10-pr588-keep-keyboard-focus-on-remove-while-its-save-runs.md`) and [#597](https://github.com/macro-inc/macro-internal/pull/597) (`postmortems/2026/2026-12-10-pr597-keep-keyboard-focus-on-save-add-and-retry-while-they-save.md`): Chromium blurs a control that becomes disabled, so a saving button loses keyboard focus.
- [#625](https://github.com/macro-inc/macro-internal/pull/625) (`postmortems/2026/2026-12-10-pr625-keep-keyboard-focus-on-a-record-s-archive-after-a-refused-save.md`): restore focus only when nothing else holds it.
- [#616](https://github.com/macro-inc/macro-internal/pull/616) (`postmortems/2026/2026-12-10-pr616-give-the-no-access-record-page-a-way-back-and-return-focus-to-share.md`) and [#542](https://github.com/macro-inc/macro-internal/pull/542) (`postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`): a page that replaces the control that had focus gives focus to its own way back.
- [#760](https://github.com/macro-inc/macro-internal/pull/760) (`postmortems/2026/2026-12-10-pr760-show-each-shared-mailboxs-remove-on-its-row.md`): the sibling row action in the same list keeps focus on something still there.
