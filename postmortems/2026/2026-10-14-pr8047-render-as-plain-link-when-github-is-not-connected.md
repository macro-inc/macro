---
pr: 8047
title: "fix(pr-mention): render as plain link when GitHub is not connected"
date: 2026-10-14
area: "pr-mention"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
severity: user-facing
source: backfilled
---

# fix(pr-mention): render as plain link when GitHub is not connected

[#8047](https://github.com/macro-inc/macro/pull/8047), merged 2026-10-14.

## Symptom

When a user doesn't have GitHub linked to their Macro account, PR mentions were still rendering with the fancy interactive PR mention UI, but they couldn't be resolved. This led to a confusing UX where the mentions looked functional but showed "unsynced" state.

## Root cause

_not recorded_

## Fix

PR mentions now check the user's GitHub connection status and gracefully degrade to plain text links when GitHub is not connected. This ensures users can still access PRs via GitHub even without the integration.

**Changes:**
- Check GitHub link status using `useGithubLinkStatusQuery`
- Render a plain `<a>` tag when GitHub is unlinked or needs reauthentication
- Keep the fancy mention UI when GitHub is properly connected
- Enter / keyboard activation opens the GitHub URL in the plain-link case (including when the mention still has a Macro id)
- Added test coverage for linked, unlinked, reauthentication-required, nonempty-id, and Enter behavior

## How it was found

_not recorded_

## Prevention

- ✅ TypeScript compilation passes (`bun run check`)
- ✅ Unit tests pass (`bun run test -- PullRequestMention.test.tsx` — 8/8)
- ⚠️ Manual browser testing blocked by Docker rate limit earlier — deploy preview available for verification

## Prior art

_not recorded_
