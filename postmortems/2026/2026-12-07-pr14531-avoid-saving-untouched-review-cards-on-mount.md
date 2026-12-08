---
pr: 14531
title: "fix(email): avoid saving untouched review cards on mount"
date: 2026-12-07
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/agent-review.app.e2e.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/email/DraftComposer.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "postmortems/2026/2026-11-04-pr9571-keep-review-cards-live-without-locking-during.md"
  - "postmortems/2026/2026-12-07-pr14531-avoid-saving-untouched-review-cards-on-mount.md"
severity: user-facing
source: written
---

# fix(email): avoid saving untouched review cards on mount

[#14531](https://github.com/macro-inc/macro/pull/14531), merged 2026-12-07.

## Symptom

Opening an untouched email review wrote an edit. If that unnecessary request failed, the card showed a save error about edits the user had not made.

## Root cause

`MarkdownTextarea` deliberately notifies consumers while importing initial content, before calling `onInitialized`. The email composer treated that notification as a user edit. Its exported HTML and normalized recipient fields differed from the loaded draft, so the review controller's equality check could not suppress the write. The cause of the observed request failure itself remains unknown; available telemetry does not identify a revision conflict.

## Fix

Ignore body-change notifications until the email editor is initialized. Keep normalization in memory and preserve the shared editor callback for other consumers. Actual edits still save, and Send and batch submission independently collect normalized HTML and flush before acting; nothing depends on persistence during mount. Correct the earlier postmortem that claimed this suppression had already landed.

## How it was found

Tracing initialization callbacks and reading the earlier fix's merged code exposed the unnecessary write. A real-composer browser regression observed one edit POST on an untouched open for both Markdown and HTML.

## Prevention

Both untouched-open regressions fail without the guard. The browser suite verifies no write on open or reopen, real typing still saves, and an untouched Markdown draft saves normalized HTML before submission. Existing remote-update, late-presentation, and poll-during-save cases also pass. Controller conflict handling and queued restoration remain unchanged.

## Prior art

- [#9571](https://github.com/macro-inc/macro/pull/9571): intended to avoid untouched-open writes, but its merged implementation omitted that behavior and its browser tests awaited a mount save.
- [#9610](https://github.com/macro-inc/macro/pull/9610): copied the mount-save wait into announced-revision coverage.
- [#770](https://github.com/macro-inc/macro/pull/770): deliberately retained the editor's initial change callback for consumers needing initial Markdown state; keep the guard in the email composer.
- [#11810](https://github.com/macro-inc/macro/pull/11810): restored values must replace queued or in-flight edits; do not deduplicate against the original draft globally.
- [#10015](https://github.com/macro-inc/macro/pull/10015): remote edits remount an untouched composer; reopening must not create another local write.
- [#11273](https://github.com/macro-inc/macro/pull/11273): normalize initial editor state without treating it as a user edit.
