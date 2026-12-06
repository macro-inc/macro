---
pr: 14357
title: "fix(email-e2e): move the IMAP lab's host ports below the ephemeral range"
date: 2026-12-06
area: "email-e2e"
crates:
  - "email_e2e"
  - "imap_engine"
paths:
  - ".github/workflows/pr-ci.yml"
  - "checks/checks/python/compose_host_ports.py"
  - "checks/tests/test_compose_host_ports.py"
  - "crates/email_e2e/src/imap.rs"
  - "crates/imap_engine/src/outbound/protocol/test.rs"
  - "crates/imap_engine/src/outbound/protocol/test/fault.rs"
  - "crates/imap_engine/src/outbound/protocol/test/idle_gap.rs"
  - "crates/imap_engine/src/outbound/protocol/test/scale.rs"
  - "docker/imap-lab/AGENTS.md"
  - "docker/imap-lab/README.md"
  - "docker/imap-lab/check.py"
  - "docker/imap-lab/compose.yaml"
  - "docker/imap-lab/control.py"
  - "docker/imap-lab/stalwart.py"
  - "docker/imap-lab/test_control.py"
  - "docs/architecture/imap-engine.md"
  - "postmortems/2026/2026-12-06-pr14357-move-the-imap-lab-s-host-ports-below-the-ephemeral.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_conventions.rs"
severity: ci
source: written
---

# fix(email-e2e): move the IMAP lab's host ports below the ephemeral range

[#14357](https://github.com/macro-inc/macro/pull/14357).

## Symptom

One shard of Email end-to-end on `main` failed at "start the real IMAP and
SMTP lab": `failed to bind host port 127.0.0.1:35456/tcp: address already in
use`. Its scenarios produced no results, so the coverage report then failed
with 356 scenarios missing.

## Root cause

`docker/imap-lab/compose.yaml` published every fixed host port (35143-37992)
inside Linux's default ephemeral range, 32768-60999. Any outbound socket on
the runner (the job's service containers, sccache, cargo) can be given one of
those ports as its source port, and Compose then cannot bind it.

## Fix

Move the lab's host ports below the ephemeral range and below the 20000-31999
windows of named local stacks: Dovecot, Mailpit and KMS to 19xxx, Stalwart to
17xxx, the `e2e` profile's SQS and Kafka to 16924 and 16992. Every constant
that repeats them (the email E2E harness, the engine's protocol tests, the
lab's scripts and docs) moves with them.

## How it was found

The main-branch Email end-to-end alert and the shard's job log.

## Prevention

`checks/checks/python/compose_host_ports.py` fails Conventions when any Compose
file in the repository publishes a fixed host port in 32768-60999, and the
Conventions workflow now runs when a Compose file changes.

## Prior art

- [#9898](https://github.com/macro-inc/macro/pull/9898): moved named local
  stack windows to 20000-31999 for the same reason; the IMAP lab added later
  did not follow it, and nothing checked.
- [#10545](https://github.com/macro-inc/macro/pull/10545)
  `postmortems/2026/2026-11-12-pr10545-keep-the-unreachable-github-test-s-port-held.md`:
  a released port reused by another socket; hold or avoid contested ports.
