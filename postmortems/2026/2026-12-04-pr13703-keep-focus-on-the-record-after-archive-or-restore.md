---
pr: 13703
title: "fix(crm): keep focus on the record after Archive or Restore"
date: 2026-12-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/components/record-tabs.tsx"
  - "apps/web/src/features/crm/browser-test/archive/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): keep focus on the record after Archive or Restore

[#13703](https://github.com/macro-inc/macro/pull/13703), opened 2026-12-04.

## Symptom

On a company's or person's page, pressing Archive or Restore with the keyboard could leave focus on the page body, so the next Tab started again at the top of the app. It happened after Restore with the details panel closed, after Archive with Emails or another section open, after any direct person Restore, and after a failed person Restore.

## Root cause

Archive lives in the details panel and Restore beside the record's name on Overview, so each change unmounts the control that was pressed. Its cleanup looked for the opposite control across the page on the next frame and focused it. When that control wasn't mounted (details closed, or another section open) nothing took focus. A direct person Restore skipped the refocus altogether: the button is disabled while it saves, so by cleanup it no longer held focus, and the cleanup took that to mean focus had moved on. A failed save re-enabled the button without focusing it.

## Fix

The control records when the change starts whether focus should come back. On the next frame, if nothing holds focus, it tries a details sheet that stays open, then the opposite control in the same split, then the open section's control (its tab, or on touch the section picker), then the split itself. A failed direct Restore focuses Restore again once it is enabled.

## How it was found

Seen on a dev preview while checking keyboard archive and restore for #13649. A review of the first fix found that the page-wide lookup could move focus into another split showing the same record, and that a refocus decided at the start of a save could pull focus back from where the person had moved it.

## Prevention

The CRM archive browser harness wraps the record in a split as the app does and can show a second split with the same person. Its tests press Archive and Restore from the keyboard with the details closed, with Emails open, with the details open, with the record in another split, with the save failing, and with focus moved during a held save, on desktop and phone. They fail without the fix, except two that guard it: archiving from the phone details sheet, which already kept focus in the sheet, and the moved-focus case.

## Prior art

- #9572 (feat(crm): unify archive and restore controls): added the refocus of the opposite control that this extends.
- #13649 (fix(crm): say why a record's emails are hidden instead of failing to load): the change whose preview walk found this.
