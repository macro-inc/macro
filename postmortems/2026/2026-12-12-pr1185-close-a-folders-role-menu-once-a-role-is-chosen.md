---
pr: 1185
title: "fix(imap): close a folder's role menu once a role is chosen"
date: 2026-12-12
area: "imap"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/settings/components/imap-mailbox-parts.tsx"
severity: user-facing
source: written
---

# fix(imap): close a folder's role menu once a role is chosen

[#1185](https://github.com/macro-inc/macro-internal/pull/1185).

## Symptom

In an IMAP inbox's Mailbox settings, choosing a folder's role (Sent, Archive,
Other and so on) took effect, but the role menu stayed open over the settings
until the user pressed Escape or clicked elsewhere.

## Root cause

The role menu is a Kobalte radio menu (`Dropdown.RadioItem` in
`imap-mailbox-parts.tsx`). Kobalte keeps a menu open after a radio item is
chosen unless the item sets `closeOnSelect`, and `RoleOption` did not set it.
The app's other single-choice menus set it.

## Fix

`RoleOption` sets `closeOnSelect`, so choosing a role closes the menu.

## How it was found

The nightly Email end-to-end (full stack) IMAP test, once its earlier steps
followed the redesigned Connect email dialog, failed at choosing a folder's
role: the page snapshot showed `menu "Role for Archive"` still open with
`Other` checked. The Dec 5 nightly had failed at the same step.

## Prevention

`full-stack-imap.spec.ts` chooses a role and fails if the menu is still open
afterwards; it runs nightly on the full-stack tier.

## Prior art

- [macro-inc/macro-internal#1174](https://github.com/macro-inc/macro-internal/pull/1174):
  brought the same test's Connect email steps up to date, which exposed this.
