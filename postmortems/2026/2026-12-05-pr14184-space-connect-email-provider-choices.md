---
pr: 14184
title: "fix(email): space the Connect email provider choices on desktop"
date: 2026-12-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/email-link/ProviderDialog.tsx"
severity: user-facing
source: written
---

# fix(email): space the Connect email provider choices on desktop

[#14184](https://github.com/macro-inc/macro/pull/14184).

## Symptom

On desktop, the Connect email dialog showed its description, permissions
text and provider buttons touching each other, with the free space collected
above the footer. Phone looked right.

## Root cause

`Panel.Body scroll` passes its `class` to the `Scroll` root, but its children
render inside the viewport's content element, so the body's `flex flex-col
gap-3` never applied to them. The non-scrolling phone body puts the class on
the children's parent, which hid the difference.

## Fix

The body keeps its padding and lays its content out in an explicit inner
column: the two lines of copy together, then the provider buttons as a
full-width column with their own gap. The load error and its Try again
button are grouped the same way.

## How it was found

A UI check of the dialog on desktop.

## Prevention

None added. `team-invitations/invite-modal.tsx` is the last `Panel.Body
scroll` that passes layout classes; a lint for layout classes on a scrolling
`Panel.Body` would catch it and any new one.

## Prior art

- [#14149](https://github.com/macro-inc/macro/pull/14149): the same trap in
  IMAP Mailbox settings, fixed the same way. Its postmortem named the lint as
  prevention; it was not added, and this dialog repeated the bug.
