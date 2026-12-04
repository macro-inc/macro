---
pr: 10458
title: "fix(marketing): product page polish and a fuller Spreadsheets page"
date: 2026-11-12
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/app/routes/RouteEmail.tsx"
  - "apps/marketing/src/app/routes/RouteTasks.tsx"
  - "apps/marketing/src/features/documentation/components/page-outline-labels.ts"
  - "apps/marketing/src/features/marketing/components/HomepageResources.tsx"
  - "apps/marketing/src/features/marketing/components/SiteHeader.tsx"
  - "apps/marketing/src/features/marketing/components/TutorialVideoEmbed.tsx"
  - "apps/marketing/src/features/marketing/components/email/frozen/EmailThread.tsx"
  - "apps/marketing/src/features/marketing/components/homepage-pipeline-demo.css"
  - "apps/marketing/src/features/marketing/components/spreadsheets/SheetGrid.tsx"
  - "apps/marketing/src/features/marketing/components/spreadsheets/SheetStories.tsx"
  - "apps/marketing/src/features/marketing/components/spreadsheets/SpreadsheetStories.tsx"
  - "apps/marketing/src/features/marketing/components/spreadsheets/sheet-stories.css"
  - "apps/marketing/src/features/marketing/components/tasks/EmailTaskDemo.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/email-task-demo.css"
  - "apps/marketing/src/features/marketing/components/tutorial-video-embed.css"
  - "apps/marketing/src/features/marketing/components/workspace-story.css"
  - "apps/marketing/src/features/marketing/components/workspace/frozen/TaskComposer.tsx"
  - "apps/marketing/src/features/marketing/core/product-introductions.ts"
  - "apps/marketing/src/features/marketing/core/workspace-features.ts"
  - "apps/marketing/src/features/marketing/primitives/preloadTutorialPreview.test.ts"
  - "apps/marketing/src/features/marketing/primitives/preloadTutorialPreview.ts"
  - "apps/marketing/src/features/marketing/views/WorkspaceFeaturePage.tsx"
severity: user-facing
source: backfilled
---

# fix(marketing): product page polish and a fuller Spreadsheets page

[#10458](https://github.com/macro-inc/macro/pull/10458), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Follow-ups on the marketing site's product pages:

- On the CRM page the pipeline board fits three stages in one frame, and its cards kept the wide-layout spacing. Company names wrapped to two lines and owner names ran past the card edge.
- Opening a product page from the side panel swapped the page in before its hero's app-window frame had loaded, so the frame popped in over the wallpaper a moment later.
- The Tasks and Email sections about turning an email into a task showed a finished task with typed-in mentions, which did not show how the task comes from the email.
- The Sign Up button that ends each page shrank to a small wide pill when it stopped being the header button travelling down the page.
- After its first section the Spreadsheets page was three headings with body copy and no graphics, and it said nothing about how sheets tie into the CRM.
- The homepage offered a Mac download while the desktop app is not ready.
- The Databases introduction ran long and repeated itself, and the page's earlier headline read better than the plainer one that replaced it.

## Fix

- `homepage-pipeline-demo.css`: tighten the board, column, and card padding in the compact demo, keep company names on one line, let the owner field use the card's width, and float the move menu over the card corner instead of reserving a column for it. The frame is shortened to fit the board.
- `preloadTutorialPreview`: fetch a page's hero frame when its side-panel link is pointed at, focused, or touched, so it is usually cached by the click. `SiteHeader` calls it from one delegated handler on the navigation. In `TutorialVideoEmbed`, a frame that still is not loaded waits out of sight and fades in; a cached frame shows at once.
- `EmailTaskDemo`: a walkthrough that starts on the email, clicks the task button in its header, fills in the task composer that opens with the email already mentioned, and ends on the new task beside the email it links to. It replaces the task context demo on the Tasks and Email pages. The email thread replica gains a header actions slot and the task composer a source slot.
- `workspace-story.css`: the closing Sign Up button is the header pill at three times its size, or as large as its column allows, drawn as a static button.
- Spreadsheets: each section gets a graphic drawn on a shared `SheetGrid` with collaborator cursors. An agent's cursor moves through the sheet writing a forecast while a teammate works beside it; a renewals sheet shows company cells as CRM records with their record card; a range is charted beside the grid with a comment thread; and an Excel workbook opens as a sheet and exports back. The floating record card and comment use the app's elevated surface (a fine outline, a lit top edge, and a soft cast shadow). The page gains a CRM section and its own stories component, and its outline labels follow the new sections.
- `HomepageResources`: the Download for Mac link and its release lookup are removed. The download URL helper stays for when the link returns.
- Databases: the introduction is cut to two short paragraphs, and the hero headline is set back to "Dear Notion, meet big data."

The branch also carries a merge commit that records its earlier, already squash-merged history as a parent without taking any of its tree, so the diff is only the changes above.

Checked in a headless browser at 1280px and 390px, with the hero preview images delayed to observe the late-frame path. The marketing test suite and type check pass.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_01QNf2TUNFikmBtnEwyvSJsv

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/primitives/preloadTutorialPreview.test.ts`

## Prior art

_not recorded_
