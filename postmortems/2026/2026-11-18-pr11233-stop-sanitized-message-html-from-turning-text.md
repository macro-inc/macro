---
pr: 11233
title: "fix(email): stop sanitized message HTML from turning text into markup"
date: 2026-11-18
area: "email"
crates:
  - "email_e2e"
  - "email_service"
  - "email_utils"
paths:
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/sync_rendering.rs"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/sanitizer.rs"
  - "crates/email_utils/src/sanitizer/test.rs"
  - "services/email_service/src/bin/reverse_sfs_mappings/process.rs"
  - "services/email_service/src/bin/reverse_sfs_mappings/process/test.rs"
  - "services/email_service/src/bin/reverse_sfs_mappings/reverse_sfs_mappings.rs"
  - "services/email_service/src/util/process_pre_insert/clean_message/remove_trailing_br_tags.rs"
  - "services/email_service/src/util/process_pre_insert/clean_message/remove_trailing_br_tags/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop sanitized message HTML from turning text into markup

[#11233](https://github.com/macro-inc/macro/pull/11233), merged 2026-11-18.

## Symptom

Escaped text could disappear or change structure when sanitized email HTML was displayed.

## Root cause

Post-sanitization trailing-break cleanup reconstructed parsed HTML manually, and stylesheet cleanup could change the boundaries of the serialized style content.

## Fix

Remove trailing blank nodes from the parsed document and serialize with the HTML parser in `remove_trailing_br_tags.rs`. Preserve style boundaries during stylesheet scrubbing and adjust the reverse attachment-mapping rewrite to operate on parsed content.

## How it was found

_not recorded_

## Prevention

Add markup preservation cases in `email_utils/src/sanitizer/test.rs`, the trailing-break and reverse SFS mapping tests, and `crates/email_e2e/tests/sync_rendering.rs`.

## Prior art

- [#5711](https://github.com/macro-inc/macro/pull/5711): Earlier work to sanitize locally composed HTML before storage.
