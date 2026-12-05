---
pr: 11205
title: "fix(email-e2e): give the Focus worker's owners the Focus flag"
date: 2026-11-18
area: "email-e2e"
crates:
  - "email_e2e"
paths:
  - "Cargo.lock"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/Cargo.toml"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/src/focus.rs"
  - "crates/email_e2e/src/focus/test.rs"
  - "crates/email_e2e/src/stack.rs"
  - "crates/email_e2e/src/stack/focus_environment.rs"
  - "crates/email_e2e/tests/focus.rs"
severity: user-facing
source: enriched
---

# fix(email-e2e): give the Focus worker's owners the Focus flag

[#11205](https://github.com/macro-inc/macro/pull/11205), merged 2026-11-18.

## Symptom

All four email Focus scenarios failed because the test worker exited at startup with a missing flag configuration error.

## Root cause

The email E2E harness did not supply the keys or flag definitions now required by the owner-level Focus gate.

## Fix

The harness supplies keys and a flag definitions stand-in and enables Focus for test owners by default. Scenarios can disable it for an owner before the worker loads definitions.

## How it was found

The worker startup error named the missing project key.

## Prevention

`crates/email_e2e/src/focus/test.rs` and `crates/email_e2e/tests/focus.rs` cover the stand-in and owner gating.

## Prior art

None found.
