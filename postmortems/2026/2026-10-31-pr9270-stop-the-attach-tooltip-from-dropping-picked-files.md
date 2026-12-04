---
pr: 9270
title: "fix(email-compose): stop the Attach tooltip from dropping picked files"
date: 2026-10-31
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/directive/fileSelector.ts"
severity: user-facing
source: backfilled
---

# fix(email-compose): stop the Attach tooltip from dropping picked files

[#9270](https://github.com/macro-inc/macro/pull/9270), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

Clicking the paperclip in the email composer or a reply opened the file picker, but the picked file usually never attached: no attachment chip, no error. MACRO-4493.

The Attach buttons wire the picker with the `fileSelector` directive in their `ref`, which created one hidden file input and unhooked it on cleanup. Since the button redesign, a `Button` with a `tooltip` renders as the tooltip's trigger, and Solid re-runs that trigger's ref (after its cleanup) whenever the tooltip opens or closes. With an ordinary quick click, the picker opens, the tooltip's hover delay elapses and it opens, and the ref swaps in a new input and unhooks the one the picker reports to, so the chosen file goes nowhere.

## Fix

- `fileSelector` creates the hidden input when the control is clicked, so each picker keeps its own input and a re-run of the directive can't replace or unhook it while the picker is open. A pick that arrives after the control was removed is ignored, as it was before. Accepted types are now read at click time, so they follow reactive options.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
