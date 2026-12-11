---
pr: 907
title: "fix(crm): turn Restore off on deletions for people without the delete role"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/core/mailbox-removal.ts"
  - "apps/web/src/features/crm/queries/mailbox-removal.ts"
  - "apps/web/src/features/crm/queries/mailbox-removal.test.ts"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.test.tsx"
  - "apps/web/src/features/crm/mailbox-removal-settings.tsx"
  - "apps/web/src/features/crm/views/crm-settings.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/docs/product/crm.mdx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr907-turn-restore-off-on-deletions-without-the-delete-role.md"
severity: user-facing
source: written
---

# fix(crm): turn Restore off on deletions for people without the delete role

[#907](https://github.com/macro-inc/macro-internal/pull/907).

## Symptom

With a team's delete role set to owners only, an admin opening a deletion in Settings → CRM → Trash saw Restore all and Restore enabled. Pressing either restored nothing, and the toast said "This removal is no longer in the Trash." while the entry stayed listed.

## Root cause

The server lets only holders of `delete_records_role` restore a deletion (#809) and refuses others with `deletion_permission_required`. The web Trash never checked that role; its buttons followed only the mailbox-removal rules (the remover or an admin). The refusal was folded into the generic `permission` refusal, and the Trash's notices treat `permission` like `unavailable`, so it read as a removal that had left the Trash.

## Fix

Restore all in the Trash list, Restore all on the removal's page and each Restore are disabled on a deletion when `canDeleteRecords` is false. Their tooltip and `aria-describedby` description say who to ask, as Archive does. `deletion_permission_required` maps to its own `deletion_permission` refusal. The refused restore's toast gives the same line, naming the owner for an admin whatever settings the page read. The refusal also invalidates the team's CRM settings so the buttons turn off.

## How it was found

Found while walking a Trash restore on a PR preview with the team's delete role set to owners: restoring a deletion as an admin did nothing and showed the "no longer in the Trash" toast. The GraphQL answer carried `deletion_permission_required`.

## Prevention

`views/shared/mailbox-removal.test.tsx` renders the Trash list and a removal's page with and without the delete role. It checks:

- every Restore on a deletion is disabled, described, and does nothing when pressed;
- mailbox removals stay restorable;
- the refusal toast names who to ask.

`queries/mailbox-removal.test.ts` checks the refusal mapping and the settings re-read. All of these fail on main.

## Prior art

- #878 and #894 fixed refusal copy written for one case that promised restores or removals the reader couldn't make once a second case shared the code. The lesson applies here: check each message tied to a refusal code against every reason the server gives that code.
- #809 introduced `delete_records_role` and deletions in the Trash; the restore permission it added on the server never reached the web Trash.
