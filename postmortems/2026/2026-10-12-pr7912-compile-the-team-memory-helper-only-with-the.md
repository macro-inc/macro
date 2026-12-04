---
pr: 7912
title: "fix(call): compile the team-memory helper only with the ports feature"
date: 2026-10-12
area: "call"
crates:
  - "call"
paths:
  - "crates/call/src/domain/models.rs"
severity: user-facing
source: backfilled
---

# fix(call): compile the team-memory helper only with the ports feature

[#7912](https://github.com/macro-inc/macro/pull/7912), merged 2026-10-12.

## Symptom

Building `call` without features fails under CI's `-Dwarnings`:

```
error: function `permitted_team_memory_intent` is never used
   --> crates/call/src/domain/models.rs:692:15
    = note: `-D dead-code` implied by `-D warnings`
error: could not compile `call` (lib) due to 1 previous error
```

`permitted_team_memory_intent` is only called from `domain::service` (gated on `ports`) and `outbound::pg_call_repo::lifecycle` (gated on `outbound`, which implies `ports`). With neither feature it is dead code.

## Root cause

_not recorded_

## Fix

Gate the helper on `#[cfg(feature = "ports")]`, the feature every caller already requires.

## How it was found

_not recorded_

## Prevention

All commands used CI's `RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods"` and `SQLX_OFFLINE=true`. All exited 0:

- `cargo clippy --all-features -p search_processing_service` (the command that fails on #7890 and on `main`)
- `cargo clippy -p call --no-default-features`
- `cargo clippy -p call --no-default-features --features ports`
- `cargo clippy -p call --no-default-features --features outbound`
- `cargo clippy -p call --all-features`
- `cargo fmt -p call --check` and `just check`


<div><a href="https://cursor.com/agents/bc-685fc13a-63a6-50ac-b291-b5138f8c8c49?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-685fc13a-63a6-50ac-b291-b5138f8c8c49&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
