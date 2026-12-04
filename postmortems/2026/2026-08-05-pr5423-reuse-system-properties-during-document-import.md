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
source: backfilled
---

# fix(import): reuse system properties during document import

[#5423](https://github.com/macro-inc/macro/pull/5423), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Prefer compatible same-name definitions, including system definitions, before rejecting incompatible collisions.
- Skip inapplicable reserved system-property names instead of creating invalid custom definitions.
- Add resolver-level regression coverage and reuse existing system select options without mutating global definitions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
