---
pr: 1291
title: "fix(macrod): post the needs-input note only while the agent is still blocked"
date: 2026-12-12
area: "macrod"
crates:
  - "macrod_cli"
paths:
  - "crates/ai/macrod/cli/src/adopted/steering.rs"
  - "crates/ai/macrod/cli/src/adopted/test/herdr.rs"
  - "crates/ai/macrod/cli/src/herdr/acp_agent/permission.rs"
  - "crates/ai/macrod/cli/src/herdr/acp_agent/permission/test.rs"
  - "postmortems/2026/2026-12-12-pr1291-post-the-needs-input-note-only-while-the-agent-is-still-blocked.md"
severity: user-facing
source: written
---

# fix(macrod): post the needs-input note only while the agent is still blocked

[#1291](https://github.com/macro-inc/macro-internal/pull/1291).

## Symptom

A native session's reply in Macro could end with "The native agent needs
input in Herdr." (or "…in its local terminal." for an adopted session)
although nothing needed input: the permission dialog had already been
answered in the window or terminal.

## Root cause

`answer_permission` runs in a task spawned on a blocked transition. It read
and classified the screen first and sent the note for any screen that wasn't
a permission dialog; only then did it check that the agent was still
blocked. A dialog answered before the task ran left a plain screen, so the
note went out.

## Fix

Both bridges return unless the agent is still blocked on the same dialog
generation before reading the screen; the note is sent only for a blocked
agent whose dialog isn't recognized.

## How it was found

Code reading.

## Prevention

`herdr/acp_agent/permission/test.rs` and `adopted/test/herdr.rs` cover a
moved-on agent, a superseded generation, and a blocked agent on an
unrecognized screen.

## Prior art

- macro-inc/macro#9176: the native bridge follows the active turn and relays its permission dialogs; this keeps that relay from reporting a dialog that is gone.
