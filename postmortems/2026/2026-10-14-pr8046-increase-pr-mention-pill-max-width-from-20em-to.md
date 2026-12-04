---
pr: 8046
title: "fix(web): increase PR mention pill max-width from 20em to 32em"
date: 2026-10-14
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
severity: user-facing
source: enriched
---

# fix(web): increase PR mention pill max-width from 20em to 32em

[#8046](https://github.com/macro-inc/macro/pull/8046), merged 2026-10-14.

## Symptom

Pull request mention pills truncated titles even when more horizontal space was available.

## Root cause

`PullRequestMentionContent` capped and reserved the title width at `20em`.

## Fix

Increase the cap and reserved title width to `32em` in `PullRequestMention.tsx`. Keep the parent-width limit for smaller containers.

## How it was found

_not recorded_

## Prevention

Update the width assertions in `PullRequestMention.test.tsx`.

## Prior art

None found.
