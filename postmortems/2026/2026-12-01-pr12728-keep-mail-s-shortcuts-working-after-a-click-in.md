---
pr: 12728
title: "fix(email): keep Mail's shortcuts working after a click in its sidebar"
date: 2026-12-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/views/email-saved-views.test.tsx"
  - "apps/web/src/features/email-view/views/email-saved-views.tsx"
  - "apps/web/src/features/routine-suggestions/components/routine-suggestions-dialog.tsx"
  - "apps/web/src/features/routine-suggestions/primitives/dialog-focus-return.test.tsx"
  - "apps/web/src/features/routine-suggestions/primitives/dialog-focus-return.ts"
  - "apps/web/src/features/routine-suggestions/routine-suggestions.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep Mail's shortcuts working after a click in its sidebar

[#12728](https://github.com/macro-inc/macro/pull/12728), merged 2026-12-01.

## Symptom

After creating a saved view or closing a routine suggestion in Mail, shortcuts could stop working until another click in the list or thread.

## Root cause

Saved-view buttons had isolated hotkey scopes. A removed empty-state trigger or a triggerless dialog also left no valid place for the dialog to restore focus.

## Fix

The saved-view controls remove the isolated scope and return focus to the containing split when necessary. Routine suggestion dismissal uses an explicit focus return.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/views/email-saved-views.test.tsx` and `apps/web/src/features/routine-suggestions/primitives/dialog-focus-return.test.tsx` cover focus after closing.

## Prior art

None found.
