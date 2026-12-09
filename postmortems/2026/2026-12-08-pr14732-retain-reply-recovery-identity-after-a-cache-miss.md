---
pr: 14732
title: "fix(email): retain reply recovery identity after a cache miss"
date: 2026-12-08
area: "email"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session.ts"
  - "apps/web/src/features/email-compose/views/reply-input.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): retain reply recovery identity after a cache miss

[#14732](https://github.com/macro-inc/macro/pull/14732).

## Symptom

A reopened reply whose old draft was deleted elsewhere could save newer text under a replacement ID without a recovery notice. Attachment chips for files saved only on the deleted draft remained visible even though the replacement did not contain them.

## Root cause

The thread snapshot supplied an existing draft, but the reply view retained its server ID only if a separate draft lookup returned a committed result. When that lookup missed, the controller mounted the draft as a local handle without a saved identity baseline. A later replacement save could not match that previous handle, so the existing recovery branch skipped both its notices and attachment reconciliation.

## Fix

Use the thread-supplied ID as the replacement baseline when the lookup has no result. Preserve explicit queued results as local handles, so a first committed save is not mistaken for replacement. This uses the existing snapshot without a new request or additional mount delay; live-session identity and REST eligibility remain governed by the existing controller.

## How it was found

Repeated browser runs reproduced the missing notice and stale file chip. Diagnostic runs distinguished a missing initial cache result from a committed result; all other replacement guards matched. The diagnostics were confined to a disposable local bundle.

## Prevention

A headless controller regression supplies a thread draft with a missing cache result, then saves to a replacement ID. It checks retained text, both recovery notices, and removal of the stale attachment. Reverting the cache-miss fallback fails both notice and attachment assertions. A queued-draft case verifies that first server adoption does not trigger recovery.

## Prior art

- [#11432](https://github.com/macro-inc/macro/pull/11432) established replacement reconciliation for replies recreated by a pending save. This fixes a missing source of the initial saved identity used by that path.
- [#11255](https://github.com/macro-inc/macro/pull/11255) preserved identity through sent-elsewhere recovery so retaining newer text also produces its notice.
