---
pr: 9950
title: "fix(nix): keep Rust template stylesheets in the build source"
date: 2026-11-06
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): keep Rust template stylesheets in the build source

[#9950](https://github.com/macro-inc/macro/pull/9950), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

`services/mcp_auth_proxy`'s templates include `broker_page.css` (`{% include "broker_page.css" %}`), but the cloud storage Nix source filter drops `.css` files. The agent-harness-service deploy build has failed on every push to main since the template landed: `template "broker_page.css" not found`.

## Fix

Keep `.css` files under a Rust crate's or service's `templates/` directory in the Nix source filter. Matching every `.css` file would pull the web app's stylesheets into the Rust source hash.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
