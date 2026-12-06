---
pr: 14149
title: "fix(imap): space Mailbox settings content on desktop"
date: 2026-12-05
area: "imap"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/ImapMailboxSettings.tsx"
  - "apps/web/src/lib/core/email-link/ImapConnectDialog.tsx"
severity: user-facing
source: written
---

# fix(imap): space Mailbox settings content on desktop

[#14149](https://github.com/macro-inc/macro/pull/14149), merged 2026-12-05.

## Symptom

On desktop, Mailbox settings showed its address row, server line, setup link,
Folders section, error and Try again with no space between them. Phone looked
right. The connect dialog's Server settings trigger sat right of the field
labels.

## Root cause

`Panel.Body scroll` passes its `class` to the `Scroll` root, but its children
render inside the viewport's content element, so the body's `flex flex-col
gap-4` never applied to them. The non-scrolling phone body puts the class on
the children's parent, which hid the difference. The ghost trigger's own
horizontal padding offset its label from the field labels.

## Fix

The body keeps its padding and wraps its content in one flex column with the
gap. The trigger takes `-ml-2`, as other ghost triggers under fields do.

## How it was found

A UI check of the IMAP screens on desktop.

## Prevention

None added. `team-invitations/invite-modal.tsx` passes a flex gap to
`Panel.Body scroll` the same way; a lint for layout classes on a scrolling
`Panel.Body` would catch both.

## Prior art

None found in `postmortems/` or the git history for `Panel.Body` or `Scroll`
layout classes.
