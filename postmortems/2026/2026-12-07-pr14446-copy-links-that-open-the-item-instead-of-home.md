---
pr: 14446
title: "fix(notifications): copy links that open the item instead of Home"
date: 2026-12-07
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.ts"
  - "apps/web/src/features/next-soup/actions/entity-url.ts"
  - "apps/web/src/features/notifications-inbox/create-app-row-menu.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-copy-link.test.ts"
  - "apps/web/src/features/entity/extractors-notification/notification-row.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-stacks.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.ts"
  - "docs/agent-guide/notifications.md"
  - "postmortems/2026/2026-12-07-pr14446-copy-links-that-open-the-item-instead-of-home.md"
severity: user-facing
source: written
---

# fix(notifications): copy links that open the item instead of Home

[#14446](https://github.com/macro-inc/macro/pull/14446).

## Symptom

Copy Link on a document, task or email notification copied a link that opened
Home instead of the item, and so did a Customers discussion or a ping on a
calendar event. Channel notification links worked.

## Root cause

`notificationUrl` built `/app/<entity_type>/<id>` from the notification's
entity type. Notification entity types are not route names: `document`,
`email_thread`, `crm_company`, `crm_contact` and `calendar_event` match no
route, so the router fell through to Home. `channel`
happens to be both, which is why channel links worked. The tests covered
reminders, passwords, runtimes and teams, and no document, task or email
notification.

## Fix

The menus that offer Copy Link already hold the row's item, so the link is now
Home's link for that item (`getEntityUrl`, moved to its own module). The
notification-only cases (passwords, reminders, runtimes and teams, project
discussions, channel messages) are unchanged and come first. A Customers
record links its record route at the discussion message, and every calendar
event notification copies the event through the calendar's copy, as Home's
Copy Link does for events. Without a row item, a document takes its kind from
the notification and an email thread opens in Mail.

## How it was found

The dev walk after the notifications right-click menu shipped, pasting each
kind's copied link into a fresh tab, found the document, task and email cases;
a review of the fix found the Customers and calendar event ones.

## Prevention

The unit tests decode copied links with the app's own route decoders and
assert the route and id: markdown, task, PDF and email with and without the
row's item, and channel and Customers links with it. Project descriptions
without a row item use their file type or fall back to markdown. An event
ping is copied through the calendar, whose tests cover the deep link and
mention payload. Eleven cases fail against the old builder; two more catch
the project-description fallback found during review.

## Prior art

- [#1749](https://github.com/macro-inc/macro/pull/1749): Home listened for `email` notifications while they carry `email_thread`; notification entity types are their own vocabulary, not the app's names.
- [#645](https://github.com/macro-inc/macro/pull/645): channel attachments opened a document with its raw file type as the block name; the fix, as here, goes through `fileTypeToBlockName`.
- [#11972](https://github.com/macro-inc/macro/pull/11972): an item URL guessed a document's kind instead of taking it through `fileTypeToBlockName`.
- [#8675](https://github.com/macro-inc/macro/pull/8675): Copy Link copied a path only the catch-all route matched; a copied link is checked against what the routes resolve.
- [#13796](https://github.com/macro-inc/macro/pull/13796): the notifications row menu whose Copy Link surfaced this.
