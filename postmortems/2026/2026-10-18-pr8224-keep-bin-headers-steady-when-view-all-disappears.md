---
pr: 8224
title: "fix(mentions): keep bin headers steady when View all disappears"
date: 2026-10-18
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/knip.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.browser.e2e.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/components/ItemBin.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): keep bin headers steady when View all disappears

[#8224](https://github.com/macro-inc/macro/pull/8224), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

In the @ mentions menu, typing a filter that hides a category's **View all** button made the category header shrink and the rows jump up. #8153 changed the View all button to a fixed 24px height, but the header label next to it is only 16px tall. The header row grew to fit the button, so it was 24px tall when View all showed and 16px when it didn't. In the browser, filtering View all away moved the label up 4px and the first row up 8px.

## Fix

- `ItemBin.tsx`: give the View all button `-my-1`. It keeps its 24px hit area and hover background but no longer sets the row height. The header row is now 16px whether or not View all shows. That matches the skills menu bins (which never show View all) and the view-all header ("People (10) ... Back to everything"), whose key hint already uses a negative margin for the same reason. So the label stays in place across all three states.
- I didn't pin the row to 24px instead, because that would make the skills menu headers taller and leave a jump when switching into view-all mode.
- `MentionsMenu/browser-test/`: a fixture that mounts `ItemBin` in the menu surface with a search box, plus a Playwright test that filters View all away and checks that the label and first row don't move. It fails before the fix (label 68→64px, first row 96→88px) and passes after. It's a browser test because jsdom has no layout, and FE-55 rules out class assertions. Run it with `bunx playwright test --config src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/playwright.config.ts` from `apps/web`.
- `knip.ts`: register the fixture as an entry, like the decorator fixtures.

Real app as a seeded user: `@` (People shows View all (10)), then `@er` (View all hidden). The People label and first row stay at the same height:

[Mentions menu with View all (10)](https://cursor.com/agents/bc-7ec2349f-b75c-4fd3-8c05-9583d01790ad/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmentions-menu%2F03-mentions-menu-open.png)
[Mentions menu filtered with a teammate, View all hidden](https://cursor.com/agents/bc-7ec2349f-b75c-4fd3-8c05-9583d01790ad/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmentions-menu%2F05-filtered-no-viewall.png)

Fixture before (top) and after (bottom), with View all on the left and filtered on the right:

[Before and after: bin header height with and without View all](https://cursor.com/agents/bc-7ec2349f-b75c-4fd3-8c05-9583d01790ad/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fitem-bin-before-after.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-7ec2349f-b75c-4fd3-8c05-9583d01790ad?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-7ec2349f-b75c-4fd3-8c05-9583d01790ad&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.browser.e2e.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.html`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/item-bin.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test/playwright.config.ts`

## Prior art

_not recorded_
