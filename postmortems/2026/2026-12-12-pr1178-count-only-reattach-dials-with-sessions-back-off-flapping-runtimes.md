---
pr: 1178
title: "fix(agent-harness): count only reattach dials with sessions, back off flapping runtimes"
date: 2026-12-12
area: "agent-harness"
crates:
  - "macrod_cli"
  - "monitoring"
  - "observability"
paths:
  - "crates/ai/macrod/cli/src/runtime.rs"
  - "infra/stacks/monitoring/monitors/harness-runtimes.ts"
  - "infra/k8s/observability/cluster/modules/derived-metrics/spans.nix"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/harness-runtimes.nix"
  - "docs/runbooks/agent-harness-runtimes.md"
severity: internal
source: written
---

# fix(agent-harness): count only reattach dials with sessions, back off flapping runtimes

[#1178](https://github.com/macro-inc/macro-internal/pull/1178).

## Symptom

The prod alert "Agent runtime reattaching in a loop" fired four times in 12
hours (values 16 and 17 against a threshold of 15) for one user-paired macrod.

## Root cause

The runtime's WebSocket went silent about 10 s into every connection, and the
gateway dropped it after 6 s without a frame ("closing a WebSocket that stopped
answering pings"). The pattern matches a laptop that wakes briefly from sleep.
macrod treated any connection that had lasted 10 s as healthy, so it redialed
at once every time. Every dial listed one session and opened an
`agent.runtime.reattach` span, and the monitor counted those spans even though
no session was bound to the harness (`reattach_sessions` 0): the dials
reattached nothing.

## Fix

The monitor, its Grafana shadow rule and the dashboard panel now count only
dials with `agent.runtime.reattach_sessions` above 0 (new metric
`macro.agent_harness.runtime_reattach.with_sessions`). macrod now counts a
connection as healthy only after 60 s, so a link that keeps dying soon after
it connects backs off instead of redialing at once.

## How it was found

The alert. Datadog connect and disconnect logs and reattach spans for the
harness, matched against the replicas' silence-close warnings.

## Prevention

A unit test in `crates/ai/macrod/cli/src/runtime/test.rs` checks that a
connection dropped 20 s in backs off.

## Prior art

- #10224: bound and back off runtime reattach.
- #10237: rate limit runtime dials per harness.
- #10307: leave dormant sessions out of a runtime's dial.
