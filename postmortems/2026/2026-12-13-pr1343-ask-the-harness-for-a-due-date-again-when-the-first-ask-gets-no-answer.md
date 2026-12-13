---
pr: 1343
title: "fix(email-focus): ask the harness for a due date again when the first ask gets no answer"
date: 2026-12-13
area: "email-focus"
crates:
  - "email_focus_service"
paths:
  - "docs/runbooks/email-focus.md"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-dashboards-macro-email-focus.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/email-focus-dashboard.nix"
  - "postmortems/2026/2026-12-13-pr1343-ask-the-harness-for-a-due-date-again-when-the-first-ask-gets-no-answer.md"
  - "services/email_focus_service/src/metrics.rs"
  - "services/email_focus_service/src/outbound/harness_due_dates.rs"
  - "services/email_focus_service/src/outbound/harness_due_dates/test.rs"
severity: user-facing
source: written
---

# fix(email-focus): ask the harness for a due date again when the first ask gets no answer

[#1343](https://github.com/macro-inc/macro-internal/pull/1343).

## Symptom

"Email Focus due dates failing" fired 22 times from Dec 8 to Dec 12 2026, with
3 to 9% of due date asks failing in bursts. Each failed thread was stored
without a due date. The logs said only "the harness request failed: error
sending request".

## Root cause

The worker gave each ask 8 seconds and never retried it. The harness's model
call to the provider (`fireworks/nemotron-lightning-3p5-30b-a3b`) usually
answers in about 0.25 s, but in bursts the provider held some answers past 8 s
(the harness's spans ended at exactly 8.0 s, when the worker hung up), and a
held request rarely comes back quickly.

## Fix

Each attempt gets 4 s. An ask that timed out or found no connection is sent
once more, and both attempts fit inside the Focus service's 10 s limit. An
answered ask, failed or not, is never repeated, because it was metered.
Retries are counted (`DueDateRetries`, on the dashboard), and a failure says
whether it timed out or found no connection.

## How it was found

Datadog logs and spans for the alert windows: the failures had no harness
deploy behind them, and the harness's `chat` spans for 15-token answers took
3 to 8 s.

## Prevention

Unit tests in `harness_due_dates/test.rs` cover a stalled ask retried to
success, two stalled asks failing as timed out, and an answered failure not
retried.

## Prior art

[#11819](https://github.com/macro-inc/macro/pull/11819) stopped counting
rejected model answers as failures; failures that remained were transport
ones, which this fixes.
