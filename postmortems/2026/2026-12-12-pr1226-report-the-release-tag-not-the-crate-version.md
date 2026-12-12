---
pr: 1226
title: "fix(macrod): report the release tag, not the crate version, to the server, telemetry and agents"
date: 2026-12-12
area: "macrod"
crates:
  - "macrod_cli"
  - "macrod_core"
paths:
  - "crates/ai/macrod/cli/src/clients/link.rs"
  - "crates/ai/macrod/cli/src/runtime.rs"
  - "crates/ai/macrod/cli/src/self_knowledge.rs"
  - "crates/ai/macrod/cli/src/herdr/acp_agent.rs"
  - "crates/ai/macrod/cli/src/acp_mux.rs"
  - "crates/ai/macrod/core/src/mux.rs"
severity: user-facing
source: written
---

# fix(macrod): report the release tag, not the crate version, to the server, telemetry and agents

[#1226](https://github.com/macro-inc/macro-internal/pull/1226).

## Symptom

Every macrod, whatever its release, said it was `0.1.0`: in the
`x-macro-runtime-version` header, the `agent.runtime.client_version` span
field, herdr's and the mux's ACP `agentInfo`, and the agent's own prompt
("You are running through macrod 0.1.0"). A support diagnosis took that as
an outdated install.

## Root cause

The release tag is compiled in as `update::VERSION` (from
`MACROD_RELEASE_TAG`), and `macrod --version` prints it, but these call
sites read `env!("CARGO_PKG_VERSION")`, the crate's fixed `0.1.0`.

## Fix

Those sites use `crate::update::VERSION`, which falls back to the crate
version only in untagged builds. `macrod_core::MuxRouter::new` takes the
version, since the core crate can't see the CLI's release tag.

## How it was found

Support threads quoting "macrod 0.1.0" for installs on real releases;
reading the code showed the crate-version reads.

## Prevention

Tests: the self-knowledge prompt names `update::VERSION`, and the mux's
`initialize` answer reports the version it was given. A version a person or
server reads comes from `update::VERSION`, never `CARGO_PKG_VERSION`.

## Prior art

None found in `postmortems/` or merged fixes; `telemetry/operational/version.rs`
already preferred the release tag, which this follows.
