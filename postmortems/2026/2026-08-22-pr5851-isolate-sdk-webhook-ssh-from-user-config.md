---
pr: 5851
title: "fix(xtask_local): isolate sdk webhook ssh from user config"
date: 2026-08-22
area: "xtask_local"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/sdk_webhook.rs"
  - "tooling/xtask/crates/xtask_local/src/local/sdk_webhook/test.rs"
severity: internal
source: backfilled
---

# fix(xtask_local): isolate sdk webhook ssh from user config

[#5851](https://github.com/macro-inc/macro/pull/5851), merged 2026-08-22.

## Symptom

_not recorded_

## Root cause

`just run_local` dies on the SDK webhook relay when the host SSH client is Nix OpenSSH and `~/.ssh/config` contains Apple `UseKeychain`. That option is valid on macOS `/usr/bin/ssh` and fatal everywhere else. The launcher discarded SSH stderr, so the only signal was exit 255.

You do not need to change your personal SSH config. The localhost relay must ignore it.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Reproduced Nix OpenSSH 10.4 rejecting `UseKeychain` with exit 255, then the same client with `-F /dev/null` getting past config parse.
- Reproduced Ubuntu OpenSSH 9.6 reading passwd-home `~/.ssh/config` and dying on `UseKeychain`. Isolation flags skip that file.
- Red then green: `isolated_ssh_ignores_apple_usekeychain` and `start_surfaces_ssh_stderr`.
- `cargo test -p xtask_local`: 64 passed.
- `cargo clippy -p xtask_local -- -D warnings`: clean.



<div><a href="https://cursor.com/agents/bc-318e391f-6d60-42f1-b2b3-46bf6764cdd0?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-318e391f-6d60-42f1-b2b3-46bf6764cdd0&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
