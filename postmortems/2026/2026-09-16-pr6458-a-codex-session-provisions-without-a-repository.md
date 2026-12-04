---
pr: 6458
title: "fix(codex): a codex session provisions without a repository url"
date: 2026-09-16
area: "codex"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/outbound/egress.rs"
  - "crates/agent_harness/src/outbound/egress/test.rs"
  - "crates/agent_harness/src/testing/helpers/egress.rs"
severity: user-facing
source: backfilled
---

# fix(codex): a codex session provisions without a repository url

[#6458](https://github.com/macro-inc/macro/pull/6458), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every `@codex` session creation 500s in dev. In Datadog (`env:dev service:agent-harness-service`), `POST /agent-harness/agent-sessions` fails with:

```
failed to provision sandbox egress:
 ● configured repository url does not name a github repository
 ├ crates/agent_harness/src/outbound/egress.rs:173
 ╰ provision{repo_url="" selection=Selected { servers: [] } ...}
```

The Codex bot's `SessionDefaults` sets `repo_url: String::new()` on purpose (`services/agent_harness_service/src/main.rs:654`): a Codex cloud session works in its cloud environment's own checkout, never in a clone of this deployment's repository. But `EgressProvisioner::provision` validated that URL as `https://github.com/<owner>/<name>` for every session regardless of kind, so the empty string failed the parse and the handler answered 500 before Codex was ever contacted.

`open.rs` already knew about the exemption one line below the failure — `repo_url: (kind != AgentKind::CodexCloud).then(...)` correctly stores NULL — the validation just wasn't given the same condition. Gap from #6431.

## How it was found

_not recorded_

## Prevention

- `cargo test -p agent_harness` — 211 passed, including a new `provisions_a_session_that_has_no_repository_url` covering the Codex shape.
- `cargo clippy -p agent_harness --all-targets` clean (one pre-existing `type_complexity` warning in the codex test helpers).
- `cargo check -p agent_harness_service --all-targets`, `cargo fmt --all -- --check`, `cargo x deps --check`, `cargo x kafka-topics --check`.
- Not exercised against dev — the fix is in the harness service, so it needs a deploy to verify there.

## Prior art

_not recorded_
