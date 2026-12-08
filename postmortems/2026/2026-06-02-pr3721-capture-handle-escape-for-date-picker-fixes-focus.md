---
pr: 3721
title: "fix(compose): capture handle escape for date picker - fixes focus bug"
date: 2026-06-02
area: "compose"
crates: []
paths:
  - "js/app/packages/property/src/editors/popover/EditorPopover.tsx"
severity: user-facing
source: enriched
---

# fix(compose): capture handle escape for date picker - fixes focus bug

[#3721](https://github.com/macro-inc/macro/pull/3721), merged 2026-06-02.

## Symptom

Pressing Escape in the compose date picker could interfere with focus handling.

## Root cause

`EditorPopover.tsx` passed `close` directly to `onEscapeKeyDown` without consuming the key event before other handlers could receive it.

## Fix

`EditorPopover` handles Escape in capture phase, suppresses propagation, and closes the popover. It removes the window listener on cleanup and also consumes Escape received through the popover callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3514](https://github.com/macro-inc/macro/pull/3514): Earlier event propagation fix in the same popover.
