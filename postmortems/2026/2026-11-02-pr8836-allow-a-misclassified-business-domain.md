---
pr: 8836
title: "fix(crm): allow a misclassified business domain"
date: 2026-11-02
area: "crm"
crates:
  - "crm"
paths:
  - "crates/crm/AGENTS.md"
  - "crates/crm/src/domain/generic_email_domains.rs"
  - "crates/crm/src/domain/generic_email_domains/test.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): allow a misclassified business domain

[#8836](https://github.com/macro-inc/macro/pull/8836), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Company creation failed for a business domain that was incorrectly classified as generic email. Remove the incorrect blocklist entry from the shared CRM filter, with regression coverage for normalized domain variants.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
