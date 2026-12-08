---
pr: 14592
title: "fix(macro-box): never start the agent's browser ahead of Openbox"
date: 2026-12-07
area: "macro-box"
crates:
  - "macro-box"
paths:
  - "nix/macro-box/_agent.nix"
  - "nix/macro-box/_desktop-test.nix"
  - "nix/macro-box/_firecracker-test.nix"
  - "nix/macro-box/_vm-test.nix"
  - "nix/macro-box/files/agent-browser-switch"
  - "nix/macro-box/files/test-desktop-drive.py"
  - "postmortems/2026/2026-12-07-pr14592-never-start-the-agent-s-browser-ahead-of-openbox.md"
severity: user-facing
source: written
---

# fix(macro-box): never start the agent's browser ahead of Openbox

[#14592](https://github.com/macro-inc/macro/pull/14592), not yet merged.

## Symptom

On a dev agent computer, the Agent Screen showed Chromium in the left half
of the 1920x1080 display, with the right half black.

## Root cause

`macro-agent-browser-restart.service` ran `systemctl restart
macro-agent-browser.service` whenever the switcher asked for a browser
network change. Since the guest daemon applies the browser lease seconds
after boot (#14323), that request came while the agent's desktop was still
deferred (#12678). The restart started Chromium on its own: the browser
bound to the display (which pulled it in) but listed Openbox only in
`after`, not `wants`. Without a window manager `--start-maximized` does
nothing, and Openbox, started 20 s later, adopted the existing window at
its half-width size.

Restarting the display also exposed a second race. The X gate's old
socket still existed while the gate waited for Xvnc. Openbox saw the
socket, tried to connect, and exited. The browser's weak dependency let
Chromium start after Openbox's readiness wait timed out.

## Fix

The restart is `systemctl try-restart`, so it only restarts a browser that
runs; one that hasn't started snapshots the published network when the
desktop starts it. An X request confirms the display can accept clients,
including across restarts. The browser is bound to Openbox and ordered
after it, so a failed Openbox start blocks Chromium. Openbox's
`ExecStartPost` waits for `_NET_SUPPORTING_WM_CHECK` on the root window.
Chromium maps its window once Openbox manages the display.

## How it was found

The computer's journal: `macro-agent-browser.service` started at 19:17:51,
`macro-agent-openbox.service` at 19:18:11, right after the browser
switcher's restart request.

## Prevention

A `macro-box` VM subtest stops the desktop, sends the switcher's request,
and asserts the browser, Openbox and the display stay down; then starts
the desktop and asserts the Chromium window is maximized at 1920 px wide,
and that a request while the browser runs still restarts it.
The desktop upload test opens the picker by keyboard. On slow runners,
AT-SPI traversal could stop before it reached the file input. The
native-app test exercises AT-SPI actions and tree discovery.
The Firecracker restore test waits for home setup to finish before
checking the adapter symlink that setup creates after the mount.

## Prior art

- #12678 deferred the agent's desktop until the agent starts; the
  path-triggered browser restart wasn't made to wait for it.
- #14323 had the guest daemon apply the lease (and publish the browser
  network) early, which made the switch fire before the desktop.
- #14212 last changed the Openbox unit; its default `rc.xml` is kept.
