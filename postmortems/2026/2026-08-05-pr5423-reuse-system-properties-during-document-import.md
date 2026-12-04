---
pr: 5423
title: "fix(import): reuse system properties during document import"
date: 2026-08-05
area: "import"
crates:
  - "import"
paths:
  - "crates/import/src/outbound/document_properties.rs"
  - "crates/import/src/outbound/document_properties/test.rs"
severity: user-facing
source: enriched
---

# fix(import): reuse system properties during document import

[#5423](https://github.com/macro-inc/macro/pull/5423), merged 2026-08-05.

## Symptom

Document import could reject or duplicate an incoming property whose name matched a system property.

## Root cause

`DocumentPropertiesApplicator` did not consider system definitions during normal document definition lookup and could stop at an incompatible same-name definition.

## Fix

Prefer a compatible same-name definition, including system definitions, in `document_properties.rs`. Skip inapplicable reserved names and reuse existing system select options.

## How it was found

_not recorded_

## Prevention

`crates/import/src/outbound/document_properties/test.rs` adds resolver coverage for compatible system matches and incompatible reserved names.

## Prior art

None found.
