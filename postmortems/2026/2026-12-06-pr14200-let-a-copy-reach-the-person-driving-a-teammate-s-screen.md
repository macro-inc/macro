---
pr: 14200
title: "fix(macro-box): let a copy reach the person driving a teammate's screen"
date: 2026-12-06
area: "macro-box"
crates:
  - "macro-box"
paths:
  - "nix/macro-box/_vm-test.nix"
  - "nix/macro-box/files/macro-agent-xgate.py"
  - "nix/macro-box/files/test-macro-agent-xgate.py"
  - "postmortems/2026/2026-12-06-pr14200-let-a-copy-reach-the-person-driving-a-teammate-s-screen.md"
severity: user-facing
source: written
---

# fix(macro-box): let a copy reach the person driving a teammate's screen

[#14200](https://github.com/macro-inc/macro/pull/14200), merged 2026-12-06.

## Symptom

During a screen take-over, Ctrl+C on the teammate's desktop left the viewer's clipboard unchanged; pasting from the viewer into the desktop worked. The harness recorded no `computer.screen.clipboard` span for the copy.

## Root cause

The agent's display gate (`macro-agent-xgate.py`, #13032) turns every core SendEvent into a NoOperation while a person drives, to stop the agent faking input. X hands a selection over with a SendEvent: the owner (the agent's browser) answers the requestor's ConvertSelection with a sent SelectionNotify. With Xvnc as the requestor for the person, that answer was dropped, so Xvnc never had the text and never sent cut text to the harness. A paste worked because Xvnc owns the selection then and the server itself sends the SelectionNotify.

## Fix

The gate lets a SendEvent carrying a SelectionNotify through while a person drives; every other SendEvent stays a NoOperation.

## How it was found

Take-over QA on dev (MACRO-8121): no clipboard span in the harness meant Xvnc never announced the copy. Reading the gate's list of input requests against how X transfers a selection showed the dropped SelectionNotify.

## Prevention

The gate's unit test sends a SelectionNotify and a sent key press while driving. The KVM VM test's display-gate subtest takes the clipboard behind the gate while a person drives and reads it from Xvnc's display. When the gate blocks a request kind, check the protocol's legitimate uses of it, not only the input it can make.

## Prior art

- [#13032](https://github.com/macro-inc/macro/pull/13032): added the display gate and its blanket SendEvent block.
- [#13800](https://github.com/macro-inc/macro/pull/13800): extended the gating to DevTools input; block input deliberately, not whole request kinds.
- [#12891](https://github.com/macro-inc/macro/pull/12891): added copy out of the computer while driving, which relies on Xvnc getting the selection's text.
- [#14177](https://github.com/macro-inc/macro/pull/14177): another take-over break that failed silently; gate-level and end-to-end tests catch these.
