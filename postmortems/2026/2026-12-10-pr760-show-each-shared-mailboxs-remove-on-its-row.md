---
pr: 760
title: "fix(crm): show each shared mailbox's Remove on its row"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/mailbox-removal-settings.tsx"
  - "apps/web/src/features/crm/primitives/mailbox-removal.test.ts"
  - "apps/web/src/features/crm/primitives/mailbox-removal.ts"
  - "apps/web/src/features/crm/views/mailbox-removal.tsx"
  - "apps/web/src/features/crm/views/mobile/mailbox-removal.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "apps/web/src/features/settings/components/team-member-row.tsx"
  - "apps/web/src/features/settings/integration-ui.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-shared-mailboxes.spec.ts"
  - "apps/web/tests/functional/crm-shared-mailboxes/fixture.tsx"
  - "apps/web/tests/functional/crm-shared-mailboxes/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr760-show-each-shared-mailboxs-remove-on-its-row.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: written
---

# fix(crm): show each shared mailbox's Remove on its row

[#760](https://github.com/macro-inc/macro-internal/pull/760).

## Symptom

In Settings → CRM, the Shared mailboxes rows hid their only action, removing what a mailbox added, behind a ⋯ menu with a single item (a bottom sheet with a single item on phones). Owners read it as a broken menu and could not see how to remove a mailbox's records.

## Root cause

The removal UI reused the Members row pattern, where ⋯ holds several actions, for a row that has exactly one. It shipped as two device views, a desktop dropdown and a phone sheet, each wrapping that single item, so there was no visible control on either.

## Fix

The row now shows its own danger **Remove** (the settings danger-action precedent: Machines' Remove, an integration's Disconnect), named "Remove what <address> added", with the sharing status on the address line. One shared view replaces both device views. When pressing Remove opens no confirmation, focus returns to that row's Remove.

## How it was found

Product feedback with screenshots of the desktop menu and the phone sheet.

## Prevention

`apps/web/tests/functional/crm-shared-mailboxes.spec.ts` renders the real settings view and fails if a row lacks its named Remove, if an "Options for" menu button comes back, or if focus, the counting state or the phone touch size regress. It fails on the old views.

## Prior art

- [#11646](https://github.com/macro-inc/macro/pull/11646) gave Members rows a summary line and the ⋯ menu this section copied.
- [#13238](https://github.com/macro-inc/macro/pull/13238) added mailbox removal with a one-item ⋯ menu and phone sheet.
- [#13367](https://github.com/macro-inc/macro/pull/13367) polished that flow; its browser test went away with the src browser-test directories, so nothing covered the row's controls.
- [#4787](https://github.com/macro-inc/macro/pull/4787) (mobile touch menus) is related: one-item menus on touch add a tap for nothing.
