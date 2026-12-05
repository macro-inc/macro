---
pr: 14071
title: "fix(macrod): save macrod.toml by replacing it, not truncating it"
date: 2026-12-05
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/ai/teammates/macrod/Cargo.toml"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent.rs"
  - "crates/ai/teammates/macrod/src/herdr/acp_agent/credential.rs"
  - "crates/ai/teammates/macrod/src/herdr/mcp.rs"
  - "crates/ai/teammates/macrod/src/herdr/store.rs"
  - "crates/ai/teammates/macrod/src/main.rs"
  - "crates/ai/teammates/macrod/src/private_file.rs"
  - "crates/ai/teammates/macrod/src/private_file/test.rs"
  - "crates/ai/teammates/macrod/src/tui/config_form.rs"
  - "postmortems/2026/2026-12-05-pr14071-save-macrod-toml-by-replacing-it-not-truncating-it.md"
severity: user-facing
source: written
---

# fix(macrod): save macrod.toml by replacing it, not truncating it

[#14071](https://github.com/macro-inc/macro/pull/14071), merged 2026-12-05.

## Symptom

None reported. A save interrupted mid-write would leave `macrod.toml` short or empty and lose the pairing credential stored in it, so the machine would have to pair again.

## Root cause

`tui/config_form.rs` opened the config with `truncate(true)` and wrote into it in place.

## Fix

`private_file::write` writes a 0600 temporary file beside the destination, syncs it and renames it over the old file; the herdr session store's equivalent writer was folded into it.

## How it was found

Code reading during a cleanup audit of macrod.

## Prevention

`private_file` tests cover replacement, a failed write leaving the destination and no temporary file, owner-only mode and symlinks.

## Prior art

None found in macrod. Other crates already write atomically (`codex_cloud_agents` credentials, `agent_git` bare repo store).
