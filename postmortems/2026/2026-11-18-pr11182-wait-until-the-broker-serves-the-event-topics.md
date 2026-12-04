---
pr: 11182
title: "fix(email-e2e): wait until the broker serves the event topics"
date: 2026-11-18
area: "email-e2e"
crates:
  - "email_e2e"
paths:
  - ".github/workflows/email_e2e.yml"
  - ".github/workflows/email_e2e_browser.yml"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/src/infra/kafka.rs"
  - "crates/email_e2e/src/stack.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/email_e2e.rs"
severity: user-facing
source: enriched
---

# fix(email-e2e): wait until the broker serves the event topics

[#11182](https://github.com/macro-inc/macro/pull/11182), merged 2026-11-18.

## Symptom

Email end-to-end jobs could fail at service startup with `UnknownTopicOrPartition` for `macro.notifications`.

## Root cause

The harness started the service after the Kafka controller accepted topic creation but before the broker served partition metadata. Consumer offset partition initialization delayed that visibility.

## Fix

Make `ensure_topics()` in `email_e2e` wait for the broker to serve the topics before startup. Reduce the test broker's consumer offset topic to one partition.

## How it was found

The PR body records the startup error and broker logs showing delayed partition creation.

## Prevention

No new regression test added.

## Prior art

None found.
