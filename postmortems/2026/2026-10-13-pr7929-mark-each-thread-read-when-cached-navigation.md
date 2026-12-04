---
pr: 7929
title: "fix(email): mark each thread read when cached navigation keeps the view mounted"
date: 2026-10-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
severity: user-facing
source: enriched
---

# fix(email): mark each thread read when cached navigation keeps the view mounted

[#7929](https://github.com/macro-inc/macro/pull/7929), merged 2026-10-13.

## Symptom

Moving between cached email threads could leave the next thread unread.

## Root cause

`EmailDebouncedReadMarker` marked on mount, but `EmailThreadLoadGate` stayed mounted across cached navigation and reused the marker.

## Fix

Key the marker by thread ID in `EmailThreadLoadGate.tsx`. Each thread gets its own debounce while the body remains mounted.

## How it was found

The new load gate test observed only the first thread being marked read.

## Prevention

Added cached navigation coverage in `EmailThreadLoadGate.test.tsx`.

## Prior art

- [#7042](https://github.com/macro-inc/macro/pull/7042): Prewarming made cached navigation more common and prompted this fix.
