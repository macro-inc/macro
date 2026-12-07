---
pr: 5890
title: "fix(email): keep HTML mail readable without shrinking it to dust"
date: 2026-08-27
area: "email"
crates:
  - "web"
paths:
  - "CLAUDE.md"
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/CLAUDE.md"
  - "apps/web/justfile"
  - "apps/web/src/features/block-email/component/EmailMessageBody.tsx"
  - "apps/web/src/features/block-email/util/emailBodyContainmentCss.ts"
  - "apps/web/src/features/block-email/util/fitToWidthZoom.test.ts"
  - "apps/web/src/features/block-email/util/fitToWidthZoom.ts"
  - "apps/web/src/lib/core/email/tests/email-rendering.pw.ts"
  - "apps/web/src/lib/core/email/tests/fixtures/github-pr-review.json"
  - "apps/web/src/lib/core/email/tests/fixtures/wide-table.json"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/github-pr-review-macro-dark.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/github-pr-review-macro-light.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/google-calendar-invite-macro-dark.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/google-calendar-invite-macro-light.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/nested-quotes-macro-dark.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/nested-quotes-macro-light.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/styled-email-macro-dark.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/styled-email-macro-light.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/wide-table-360-macro-dark.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/wide-table-360-macro-light.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/wide-table-800-macro-dark.png"
  - "apps/web/src/lib/core/email/tests/snapshots/email-rendering.pw.ts/wide-table-800-macro-light.png"
  - "justfile"
  - "tooling/seed_cli/Cargo.toml"
  - "tooling/seed_cli/src/entity/scenario/apply.rs"
  - "tooling/seed_cli/src/entity/scenario/apply/test.rs"
  - "tooling/seed_cli/src/entity/scenario/spec.rs"
  - "tooling/seed_cli/src/entity/scenario/spec/test.rs"
severity: user-facing
source: enriched
---

# fix(email): keep HTML mail readable without shrinking it to dust

[#5890](https://github.com/macro-inc/macro/pull/5890), merged 2026-08-27.

## Symptom

HTML email with a long unwrapped review line could shrink until the text was unreadable.

## Root cause

`EmailMessageBody.tsx` computed zoom from the widest content even when an unwrapped `pre` line made that width much larger than the pane.

## Fix

`emailBodyContainmentCss.ts` wraps `pre` and `code`. `fitToWidthZoom.ts` floors scaling at 0.7, and `EmailMessageBody.tsx` allows horizontal scrolling when wide content still overflows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-email/util/fitToWidthZoom.test.ts` covers the zoom floor. `apps/web/src/lib/core/email/tests/email-rendering.pw.ts` adds render snapshots for review mail and a wide table at two widths.

## Prior art

None found.
