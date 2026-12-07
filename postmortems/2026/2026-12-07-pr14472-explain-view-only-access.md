---
pr: 14472
title: "fix(discussions): explain view-only access"
date: 2026-12-07
area: "discussions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/messages/EntityConversation.tsx"
  - "apps/web/src/components/discussion/mobile-discussion.tsx"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/src/lib/core/messages/browser-test/guest-thread.tsx"
  - "apps/web/src/lib/core/messages/browser-test/guest-thread.browser.e2e.ts"
  - "docs/agent-guide/tasks.md"
  - "apps/web/src/components/discussion/AGENTS.md"
severity: user-facing
source: written
---

# fix(discussions): explain view-only access

[#14472](https://github.com/macro-inc/macro/pull/14472), not merged.

## Symptom

View-only project and task readers saw an empty Discussion heading. Empty phone discussions invited readers to start a discussion even though they could not post.

## Root cause

The shared conversation gated its composer on write permission without rendering a fallback. The phone presentation chose its empty entry without considering permission.

## Fix

Show a muted view-only notice in shared conversation content and the empty phone entry. Keep saved messages readable, preserve comment permission, and show the notice for empty touch-document discussions too.

## How it was found

Reproduced with an owner and a separate view-only reader on throwaway project and task fixtures, on desktop and a touch phone viewport.

## Prevention

Extended the existing real-component browser fixture. Regression cases fail before the fix on desktop and phone, then check empty and populated viewer discussions and preserve the composer for comment access.

## Prior art

[#3863](https://github.com/macro-inc/macro/pull/3863), `postmortems/2026/2026-06-09-pr3863-proper-reactivity-for-task-edit-fix-md-proper.md`: preserve comment access separately from edit access and keep permission reads reactive.
