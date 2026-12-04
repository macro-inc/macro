---
pr: 7974
title: "fix(pr-mention): keep PR mentions a fixed height in channels"
date: 2026-10-13
area: "pr-mention"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/pr-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/pr-mention.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(pr-mention): keep PR mentions a fixed height in channels

[#7974](https://github.com/macro-inc/macro/pull/7974), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **One-line chip.** The face is now an inline-flex box capped at `min(20em, 100%)`. The title truncates with an ellipsis, `#N` stays visible, and the full title is in the hover card.
- **No placeholder swap.** `query.data` is gated on `isSuccess` instead of suspending. Until the PR resolves, the chip renders its stored label in the resolved `title #N` form, so a mention composed in Macro (whose label already has the title) looks identical before and after. The status icon stays neutral until the PR state is known.
- **Reserved width for URL-only mentions.** A chip whose markup carries no title takes the full 20em up front, so the title fills space it already occupies. This is decided from the markup, not the cache, so remounts render the same size.
- Added a browser fixture (`decorator/browser-test/pr-mention.html`) that records every height each message takes from mount through resolution, and a short note in the documents agent guide.

Trade-off: in a sent message, an agent-written mention with a short title keeps the 20em box, so there's some trailing space after `#N`.

## How it was found

_not recorded_

## Prevention

- `PullRequestMention.test.tsx` (new): stored-label face matches the resolved face with no suspend, only the title truncates, and URL-only mentions keep their reserved width. The stored-label and truncation tests fail against the original component.
- Decorator, StaticMarkdown, and text-paste suites pass (175 tests), plus `AgentPullRequestChip.test.tsx`.
- `bun run type-check`, Biome, and `just check` pass.
- Headless Chrome against the fixture for the before/after heights above.
- Not covered: the live channel view with real synced PRs (the local stack has no GitHub data), and Safari.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-255c4ca2-9017-4f33-b30b-9719cf56940c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-255c4ca2-9017-4f33-b30b-9719cf56940c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
