---
pr: 11758
title: "fix(email): list the Outlook webhook's cases for email e2e coverage again"
date: 2026-11-21
area: "email"
crates:
  - "email_e2e"
  - "email_service"
paths:
  - "crates/email_e2e/coverage/entrypoints.tsv"
  - "crates/email_e2e/coverage/sources.toml"
  - "services/email_service/src/api/outlook.rs"
  - "services/email_service/src/api/outlook/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): list the Outlook webhook's cases for email e2e coverage again

[#11758](https://github.com/macro-inc/macro/pull/11758), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`email-coverage list` reads the Outlook webhook's cases from the `lifecycle_event` match in the webhook handler itself, and the notified-message change moved that match into a helper, so main's email e2e coverage job failed at `list --check`. This moves the match back into the handler, with a comment saying why it stays there; the message id still comes from `Notification::message()`, which the unit test covers, while the lifecycle mapping is covered by the e2e scenarios as before. It also adds `outlook_flags.rs`, where the live-pass flag's refresh loop moved, as a loop source, and regenerates `entrypoints.tsv`: the same webhook keys, that loop under its new name, and line numbers other changes had moved.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
