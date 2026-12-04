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
source: backfilled
---

# fix(email): keep HTML mail readable without shrinking it to dust

[#5890](https://github.com/macro-inc/macro/pull/5890), merged 2026-08-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

GitHub review mail uses one long `pre` line. The reader used the full width of that line to set zoom. The message became too small to read.

This change wraps `pre` and `code` like Gmail. If a designed table is still wider than the pane, zoom does not go below 0.7. If the table is still wider after that, the message scrolls sideways.

Seed scenarios can supply an HTML body. Apply runs that HTML through `sanitize_email_html` before it writes `body_html_sanitized`.

Email rendering snapshots are available from the repo root. The snapshots mount the same shadow host as the reader. A GitHub-style fixture proves wrap. A wide table fixture proves the 0.7 floor at 360px and at 800px.

Claude Code reads `CLAUDE.md`, not `AGENTS.md`. `apps/web/CLAUDE.md` now contains `@AGENTS.md`, so Claude loads the web agent file at session start. The bun command and the snapshot recipes live in `AGENTS.md`.

## How it was found

_not recorded_

## Prevention

1. From the repo root, run `just test-email-rendering`.
2. From `apps/web`, run `bunx --bun vitest run --project block-email src/features/block-email/util/fitToWidthZoom.test.ts`.
3. From the repo root, run `cargo test -p seed_cli`.
4. If you open a GitHub review thread, make sure that the diff text stays at normal size and wraps.
5. If you open a designed newsletter on a wide pane, make sure that the table layout holds.
6. If the pane is narrow, make sure that the newsletter shrinks no further than 0.7 and then scrolls.
7. Make sure that welcome mail and short plaintext mail look normal.

Do not set every table to `max-width: 100%`. That path is not part of this change.

## Prior art

_not recorded_
