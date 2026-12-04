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
source: backfilled
---

# fix(web): keep reading links the same color as the text

[#9459](https://github.com/macro-inc/macro/pull/9459), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Reading links used the accent color. In the default themes that accent is blue, so a document title or markdown link rendered blue next to white prose, while other chips stayed the color of the sentence.

[Document title before and after, blue accent versus the surrounding text color](https://cursor.com/agents/bc-30f63f7d-a888-4397-add5-6d101a77dc05/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flink-color.png)

## Fix

- Markdown links use the surrounding text color and the same hairline underline as mentions.
- Mention titles, folder names, description anchors, fetched URLs, and phone links no longer force the accent color.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
