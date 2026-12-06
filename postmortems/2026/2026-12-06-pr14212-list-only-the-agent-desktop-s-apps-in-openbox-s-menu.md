---
pr: 14212
title: "fix(macro-box): list only the agent desktop's apps in Openbox's menu"
date: 2026-12-06
area: "macro-box"
crates:
  - "macro-box"
paths:
  - "nix/macro-box/_agent.nix"
  - "nix/macro-box/_desktop-test.nix"
severity: user-facing
source: written
---

# fix(macro-box): list only the agent desktop's apps in Openbox's menu

[#14212](https://github.com/macro-inc/macro/pull/14212), merged _not yet_.

## Symptom

Asked to open a text editor with its desktop tools, a dev agent teammate
went to its desktop's root menu, and every editor there failed with "No
such file or directory". It reported it couldn't open one. Anyone who
takes over the screen sees the same menu.

## Root cause

`macro-agent-openbox` ran Openbox with no configuration of its own, so it
read the package's `etc/xdg/openbox/menu.xml`. That menu lists editors,
terminals and browsers by name (gedit, kate and others) for a full desktop.
The image ships one app, Mousepad, which isn't in it.

## Fix

The image keeps its desktop apps in one list (`desktopApps`), which both
puts them on the system profile and generates Openbox's menu. The menu's
directory comes first in Openbox's `XDG_CONFIG_DIRS`, so rc.xml still comes
from the package and what the menu starts keeps `/etc/xdg`.

## How it was found

Proving the desktop tools on a dev teammate end to end: the native-app step
failed while the browser-chrome step passed.

## Prevention

`macro-box-desktop` checks that Openbox runs with the generated menu and
that every command it lists resolves as the agent.

## Prior art

None found.
