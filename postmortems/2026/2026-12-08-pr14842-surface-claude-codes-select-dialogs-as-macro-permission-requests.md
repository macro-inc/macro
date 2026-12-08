---
pr: 14842
title: "fix(macrod): surface Claude Code's select dialogs as Macro permission requests"
date: 2026-12-08
area: "macrod"
crates:
  - "macrod"
paths:
  - "crates/ai/teammates/macrod/README.md"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent/permission.rs"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent/permission/test.rs"
  - "crates/ai/teammates/macrod/src/herdr/controls.rs"
  - "crates/ai/teammates/macrod/src/herdr/controls/test.rs"
severity: user-facing
source: written
---

# fix(macrod): surface Claude Code's select dialogs as Macro permission requests

[#14842](https://github.com/macro-inc/macro/pull/14842).

## Symptom

In a native (herdr) Claude Code session, Claude Code's request to use an app
showed in Macro only as "The native agent needs input in Herdr.", with no way to
grant it from Macro.

## Root cause

`controls::approve_key` recognized only "Do you want to proceed?" with a
numbered "1. Yes". The app access dialog is a cursor menu ("❯ Deny ... / Allow
for this session") with "Enter to confirm · Esc to cancel", so
`answer_permission` fell through to the plain text message.

## Fix

`controls::select_menu` reads Claude Code select dialogs whose answers sit one
per line under the cursor and returns the allowing answers with the keys that
pick them (number, or up/down then Enter). `answer_permission` offers them to
Macro with Reject (Esc). Unreadable menus and the exit confirmation still stay
in the TUI.

## How it was found

A user report with screenshots of Macro and the herdr TUI, then code reading of
`answer_permission`.

## Prevention

Parser tests for accepted and refused menus, and an adapter test answering the
app access dialog from Macro.

## Prior art

- [#7365](https://github.com/macro-inc/macro/pull/7365): native controls answer only a recognized dialog, rechecked before pressing keys; this keeps that recheck.
