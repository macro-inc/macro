---
pr: 10630
title: "fix(email): page inbox previews by 20 when no limit is given"
date: 2026-11-13
area: "email"
crates:
  - "email"
  - "sdk"
paths:
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/previews/test.rs"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/tests/email-inbox-paging.test.ts"
severity: user-facing
source: enriched
---

# fix(email): page inbox previews by 20 when no limit is given

[#10630](https://github.com/macro-inc/macro/pull/10630), merged 2026-11-13.

## Symptom

SDK inbox iteration fetched one thread per request when callers omitted page size.

## Root cause

The preview service clamped the omitted limit's zero default to one, and the SDK sent no limit by default.

## Fix

Default the preview route to 20 in `email/src/domain/service/previews.rs`. Always send a positive page size from `packages/sdk/src/entities/email/namespace.ts`, defaulting to 50 and capping it at 500.

## How it was found

_not recorded_

## Prevention

`email/src/domain/service/previews/test.rs` covers default and bounded limits. `packages/sdk/tests/email-inbox-paging.test.ts` checks iterator requests and invalid sizes.

## Prior art

None found.
