---
pr: 9459
title: "fix(web): keep reading links the same color as the text"
date: 2026-11-03
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/FileSidePanelSections.tsx"
  - "apps/web/src/features/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "apps/web/src/features/block-pr/side-panel/github-pull-request.tsx"
  - "apps/web/src/features/calendar-team/components/team-event-details.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/email-message/components/calendar-invite-card.tsx"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/WebFetch.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/AgentSessionMentionLabel.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/BookingLinkMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/TagMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/theme.ts"
severity: user-facing
source: enriched
---

# fix(web): keep reading links the same color as the text

[#9459](https://github.com/macro-inc/macro/pull/9459), merged 2026-11-03.

## Symptom

Reading links and some mention labels used accent-colored ink next to ordinary prose.

## Root cause

Markdown and reading surfaces explicitly applied the link or accent color to their anchors and labels.

## Fix

Markdown links inherit the surrounding text color and use a subtle underline. Reading components such as `EventDetails.tsx`, `DocumentPreview.tsx`, and `WebFetch.tsx` also use their surrounding ink.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
