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
source: enriched
---

# fix(crm): allow a misclassified business domain

[#8836](https://github.com/macro-inc/macro/pull/8836), merged 2026-11-02.

## Symptom

Creating a company failed for a valid business domain.

## Root cause

The shared generic-email domain list incorrectly classified the business domain as a personal email provider.

## Fix

`generic_email_domains.rs` removes the incorrect entry. The shared classifier allows the domain for company creation and email-driven contact population.

## How it was found

_not recorded_

## Prevention

`crates/crm/src/domain/generic_email_domains/test.rs` checks case, whitespace, and hostname variations for the corrected entry.

## Prior art

None found.
