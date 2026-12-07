---
pr: 13658
title: "fix(macrod): find a harness that runs under another name in the panel"
date: 2026-12-04
area: "macrod"
crates:
  - "macrod"
paths:
  - "crates/ai/teammates/macrod/src/tui/platform.rs"
  - "crates/ai/teammates/macrod/src/tui/process.rs"
  - "crates/ai/teammates/macrod/src/tui/process/test.rs"
severity: user-facing
source: written
---

# fix(macrod): find a harness that runs under another name in the panel

[#13658](https://github.com/macro-inc/macro/pull/13658).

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
panel records the pid of each browser helper it starts and leaves those out
too, so a harness that is macrod (a native herdr agent) is not confused with
one; a thread reaps the helper once it exits, taking its pid out of the list
before the pid is freed.

## How it was found

Investigating reports of agents on customers' computers that never answered:
the panel's label was among the symptoms, and macrod was found to count its
own `ps`. Review of the fix found the exited browser helper, confirmed on a
running panel, then the helper while it is still running, and then the
helper matching by name when the harness is macrod too.

## Prevention

The fixture now lists `ps` as macrod's child and carries process states; cases
cover an agent running under its interpreter's name beside `ps`, beside an
exited child and beside a running helper, and a harness that is macrod beside
a running helper; tests list real child processes (one running, one exited and
unreaped, and a tracked helper that is left out while it runs and reaped once
it exits).

## Prior art

- [#6031](https://github.com/macro-inc/macro/pull/6031): added the panel and
  this lookup, with the `ps` fixture under init.
