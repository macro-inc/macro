---
pr: 13658
title: "fix(macrod): find a harness that runs under another name in the panel"
date: 2026-12-04
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/tui/process.rs"
  - "crates/coding_agent_worker/src/tui/process/test.rs"
severity: user-facing
source: written
---

# fix(macrod): find a harness that runs under another name in the panel

[#13658](https://github.com/macro-inc/macro/pull/13658), merged YYYY-MM-DD.

## Symptom

macrod's panel said "Harness proc: not running - check connection and Logs"
for agents installed as scripts (a Python or Node program), while the agent
was running, which read as the cause of unrelated session failures.

## Root cause

`harness_child` names macrod's child whose name matches the configured
command, or else the only child. A script runs under its interpreter's name,
so it depends on the fallback, but the `ps` that `harness_child` runs to list
the children is itself a child of macrod, so there were always at least two.
The test fixture listed `ps` as a child of init, which hid it. Once the panel
had opened a browser (pairing, machine settings), the helper that opens it,
another macrod, was a child too: while it waited for the browser to start, and
after it exited, since the panel never waits for it.

## Fix

`own_children` keeps the pid of the `ps` it spawns and leaves it out of the
list, and leaves out exited children not yet reaped (`ps` state `Z`). The
fallback to the only child sets aside children named like macrod itself, its
own helpers; a harness that is macrod (a native herdr agent) is still found by
name.

## How it was found

Investigating reports of agents on customers' computers that never answered:
the panel's label was among the symptoms, and macrod was found to count its
own `ps`. Review of the fix found the exited browser helper, confirmed on a
running panel, and then the helper while it is still running.

## Prevention

The fixture now lists `ps` as macrod's child and carries process states; cases
cover an agent running under its interpreter's name beside `ps`, beside an
exited child and beside a running helper, a helper alone, and a harness that is
macrod; tests list real child processes, one running and one exited and
unreaped, and check that only the running one is listed.

## Prior art

- [#6031](https://github.com/macro-inc/macro/pull/6031): added the panel and
  this lookup, with the `ps` fixture under init.
