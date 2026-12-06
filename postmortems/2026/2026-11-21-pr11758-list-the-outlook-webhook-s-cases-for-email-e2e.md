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
source: enriched
---

# fix(email): list the Outlook webhook's cases for email e2e coverage again

[#11758](https://github.com/macro-inc/macro/pull/11758), merged 2026-11-21.

## Symptom

The main email end-to-end coverage job failed its `list --check` step after an Outlook
webhook change.

## Root cause

The coverage extractor looks for the `lifecycle_event` match in the webhook handler, but
the change had moved it to a helper. The flag refresh loop had also moved to an unlisted
source.

## Fix

`services/email_service/src/api/outlook.rs` puts the lifecycle match back in the handler
and keeps message ID extraction in `Notification::message`.
`crates/email_e2e/coverage/sources.toml` adds the new flag loop source and the
entrypoint ledger is regenerated.

## How it was found

The email end-to-end coverage job failed its entrypoint consistency check.

## Prevention

`services/email_service/src/api/outlook/test.rs` updates coverage for message ID
extraction, and `crates/email_e2e/coverage/entrypoints.tsv` restores the lifecycle cases
tracked by the check.

## Prior art

- [#11689](https://github.com/macro-inc/macro/pull/11689): Moves notified Outlook message handling into the path this coverage fix adjusts.
