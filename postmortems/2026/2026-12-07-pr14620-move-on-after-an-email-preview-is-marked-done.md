---
pr: 14620
title: "fix(notifications): move on after an email preview is marked done"
date: 2026-12-07
area: "notifications"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/features/block-email/EmailBlockAdapter.tsx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: written
---

# fix(notifications): move on after an email preview is marked done

[#14620](https://github.com/macro-inc/macro/pull/14620), opened 2026-12-07.

## Symptom

In Notifications, the checkmark on an email shown in the preview marked the
thread done, but the preview stayed on it instead of moving to the next row.

## Root cause

The email block's done never reached the Notifications view. Its header
checkmark fell back to archiving the thread, and its list navigation
(`use-email-list-navigation.ts`) only steps within its own split. In a
preview, that split shows the Notifications view, not the thread. The view
moves on only from its own Mark done, and its feed hides a row only when it
marks the row done itself. So the row stayed listed until the server's update,
and under Unread a row read here stayed listed until the filter changed.

## Fix

`PreviewPanel` gives the block a way to hand a done to its host
(`onMarkDone`). The Notifications view takes it as the shown row's Mark done,
which hides the row, archives the thread on the server and moves the preview
and the list's focus on. The email's checkmark and `e` inside the thread use
it when the host offers it.

## How it was found

User report, then code reading of the email block's done paths in a preview.

## Prevention

None automated. The fix first had a test in the Notifications browser harness
(the preview's Mark done moving the preview and list focus on), but `main`
removed that unwired harness while this PR was open, and no CI-wired suite
mounts the Notifications view with a preview. The done reuses the row's Mark
done, whose ordering and focus handling #12849 covered.

## Prior art

- [#12849](https://github.com/macro-inc/macro/pull/12849): `e` moved the preview but not the list's focus. Every done path has to move both.
- [#13005](https://github.com/macro-inc/macro/pull/13005): a done from a click has to act on the open item, not the focused row. The preview's done acts on the shown row.
- [#2334](https://github.com/macro-inc/macro/pull/2334): an email-specific archive path skipped the list's mark-done, which is what advances. This is the same mistake, made here in a preview.
- [#201](https://github.com/macro-inc/macro/pull/201): pick the next selection before the row leaves. The row's Mark done already does this.
