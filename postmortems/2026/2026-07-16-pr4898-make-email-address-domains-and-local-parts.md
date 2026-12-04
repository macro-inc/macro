---
pr: 4898
title: "fix(search): make email address domains and local parts searchable"
date: 2026-07-16
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "infra/stacks/opensearch/helpers/constants.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
severity: user-facing
source: backfilled
---

# fix(search): make email address domains and local parts searchable

[#4898](https://github.com/macro-inc/macro/pull/4898), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email search could not match the domain half of participant addresses (keyword-only address fields queried as `(term | term@*)`), so searching a company name missed threads where it only appears in addresses. Adds an `email_parts` analyzer on a new `emails_v2` index that splits addresses into positioned segment tokens (`.parts` sub-fields on sender/reply_to/recipients/cc/bcc), and the email query matches bare words as exact segments and dotted terms as adjacency phrases — no prefix matching on addresses. Rollout: `create_indices` (creates emails_v2), `reindex_with_alias_swap.ts emails emails_v2`, then deploy; either order is safe since the query ignores unmapped sub-fields.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
