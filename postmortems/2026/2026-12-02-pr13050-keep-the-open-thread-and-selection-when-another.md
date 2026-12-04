---
pr: 13050
title: "fix(email): keep the open thread and selection when another row is done"
date: 2026-12-02
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/primitives/create-email-open-thread.test.ts"
  - "apps/web/src/features/email-view/primitives/create-email-open-thread.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(email): keep the open thread and selection when another row is done

[#13050](https://github.com/macro-inc/macro/pull/13050), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

In Mail, a row's right-click menu, hover action or swipe moves the list's cursor onto the row it acts on. Mail's list didn't tell entity actions which thread its reading pane shows, so Mark Done (or Remind me) on that row treated it as the row the list was on. With several threads selected and one open in the reading pane, marking a different thread done from its menu cleared the selection and moved the cursor past the marked row. The same happened with no thread open, and with Remind me.

## Fix

- Home already solves this for its preview: `EntityActionListState.openEntity` tells Mark Done and Remind me's advance (`movesOnWithout`, `stayOnOpenEntity` in `next-soup/actions/open-entity.ts`) which entity the list shows open. Mail now supplies it the same way, so nothing changes in the shared action code.
- `createEmailOpenThread` (`features/email-view/primitives/create-email-open-thread.ts`) reports the thread the reading pane shows while it has a row in the list. It also takes over the pane's 60 ms follow of the keyboard cursor from `EmailList`, so it knows when a follow is due. While one is, it reports nothing and actions move on from the cursor as before. This matches Home's due-preview rule.
- Refocusing the open thread's row sets the list controller's focus directly, makes that row the Shift-selection anchor, and focuses the grid without scrolling. It doesn't go through the action adapter's `onFocus`, so it never triggers a pane follow.
- When an action moves the cursor (`onFocus`), `actionMovedCursor` cancels any follow still due. The pane then follows the new row if it showed the row the cursor left, as before, or if it was about to follow the cursor. Activating a row also cancels a due follow.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/primitives/create-email-open-thread.test.ts`

## Prior art

_not recorded_
