---
pr: 10390
title: "fix(marketing): mobile graphics, clearer page copy, and new art"
date: 2026-11-12
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/src/app/routes/RouteCrm.tsx"
  - "apps/marketing/src/app/routes/RouteEmail.tsx"
  - "apps/marketing/src/app/routes/RouteTasks.tsx"
  - "apps/marketing/src/assets/app-icons/system/fill/priority-urgent-fill.svg"
  - "apps/marketing/src/assets/app-icons/system/fill/task-completed-fill.svg"
  - "apps/marketing/src/assets/app-icons/system/regular/chart-gantt.svg"
  - "apps/marketing/src/assets/app-icons/system/regular/cube.svg"
  - "apps/marketing/src/features/documentation/components/documentation-navigation.css"
  - "apps/marketing/src/features/documentation/components/page-outline-labels.ts"
  - "apps/marketing/src/features/marketing/components/BookingLinkStories.tsx"
  - "apps/marketing/src/features/marketing/components/CalendarStories.tsx"
  - "apps/marketing/src/features/marketing/components/ProductMention.tsx"
  - "apps/marketing/src/features/marketing/components/TutorialVideoEmbed.tsx"
  - "apps/marketing/src/features/marketing/components/calendar-stories.css"
  - "apps/marketing/src/features/marketing/components/channels/ChannelStories.tsx"
  - "apps/marketing/src/features/marketing/components/comparisons/FeatureComparisons.test.tsx"
  - "apps/marketing/src/features/marketing/components/comparisons/FeatureComparisons.tsx"
  - "apps/marketing/src/features/marketing/components/comparisons/feature-comparisons.css"
  - "apps/marketing/src/features/marketing/components/documents/document-stories.css"
  - "apps/marketing/src/features/marketing/components/email/EmailSignalNoiseDemo.tsx"
  - "apps/marketing/src/features/marketing/components/email/email-signal-noise.css"
  - "apps/marketing/src/features/marketing/components/forms/FormBookingGraphic.tsx"
  - "apps/marketing/src/features/marketing/components/forms/form-stories.css"
  - "apps/marketing/src/features/marketing/components/homepage-unification.css"
  - "apps/marketing/src/features/marketing/components/homepage/macro-homepage.css"
  - "apps/marketing/src/features/marketing/components/paper/DatabaseStories.tsx"
  - "apps/marketing/src/features/marketing/components/paper/DatabaseViewsGraphic.tsx"
  - "apps/marketing/src/features/marketing/components/paper/PaperChatCall.tsx"
  - "apps/marketing/src/features/marketing/components/paper/PaperEmailTask.tsx"
  - "apps/marketing/src/features/marketing/components/paper/PaperFeatureGraphic.tsx"
  - "apps/marketing/src/features/marketing/components/paper/database-views-graphic.css"
  - "apps/marketing/src/features/marketing/components/paper/paper-chat-call.css"
  - "apps/marketing/src/features/marketing/components/paper/paper-email-task.css"
  - "apps/marketing/src/features/marketing/components/pricing/savings-calculator.css"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/marketing/components/tasks/TaskContextDemo.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/TaskPaperGraphic.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/TaskViewsGraphic.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/paper/PaperTaskRow.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/paper/PaperTaskRowMobile.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/paper/PaperTaskViews.tsx"
  - "apps/marketing/src/features/marketing/components/tasks/task-paper-graphic.css"
  - "apps/marketing/src/features/marketing/components/tasks/task-views-graphic.css"
  - "apps/marketing/src/features/marketing/components/tutorial-video-embed.css"
  - "apps/marketing/src/features/marketing/core/workspace-features.ts"
  - "apps/marketing/src/features/marketing/primitives/createViewStepper.test.ts"
  - "apps/marketing/src/features/marketing/primitives/createViewStepper.ts"
  - "apps/marketing/src/features/marketing/views/ProductAgentsPage.tsx"
  - "apps/marketing/src/features/marketing/views/ProductCallsPage.tsx"
  - "apps/marketing/src/features/marketing/views/ProductChannelsPage.tsx"
  - "apps/marketing/src/features/marketing/views/ProductDocumentsPage.tsx"
  - "apps/marketing/src/features/marketing/views/ProductFormsPage.tsx"
  - "apps/marketing/src/features/marketing/views/ProductReviewsPage.tsx"
  - "apps/marketing/src/features/setup/components/FeatureOverview.tsx"
  - "apps/marketing/src/features/setup/components/WelcomeSteps.tsx"
severity: user-facing
source: backfilled
---

# fix(marketing): mobile graphics, clearer page copy, and new art

[#10390](https://github.com/macro-inc/macro/pull/10390), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The marketing site had three kinds of problem:

- **Phone layout.** Several graphics were laid out for desktop and broke at phone widths: the task property card, the pricing cost rows, four-column comparison tables, and the open navigation drawer, whose menu button turned into the logo and crowded the search field. On a fresh phone load the homepage hero and the feature diagram below it were cut by a straight line along the top until the page was scrolled. The video play button on the benefit pages did nothing on some phones.
- **Graphics that did not resemble the product** or read as unfinished: the calendar page, the task views, the database views, the email-to-task card, and the agent, inbox, and Signal vs. Noise sections. The first Docs demo was cut off at the bottom of its frame.
- **Page copy.** Product pages often led with table stakes and left their differentiator to a later section or body copy, used label-style headings such as "Tightly integrated with Mail", and in places paired a section with a graphic about something else. Fourteen section headings wrapped to two lines on desktop. Headings named other products in plain text, several integrations were sold on only one of the two pages they join, and seven products could not be rendered as a linked mention at all.

## Fix

**Phone layout**
- `task-paper-graphic.css`, `savings-calculator.css`, `feature-comparisons.css`: fit the property card, stack each pricing cost row as name and price above its plan picker, and tighten comparison tables so four columns fit. The comparison heading is removed (the title still labels the table).
- Navigation: the menu button folds into a close mark while the drawer is open, and its highlight no longer sticks after a tap.
- Homepage: the hero and the feature diagram trimmed sideways overflow with `overflow-x: clip`, and the cut lines fell exactly on those containers' top edges, which points to WebKit on iOS clipping the vertical axis too until the first repaint. Both now use a clip path, and on phones the diagram's light layer contains its halos so the page cannot grow sideways.
- `TutorialVideoEmbed`: the benefit diagram poster hid the video through a `:has()` selector while play was requested in the same tick. The pre-play styling now comes from a state class and the video is never hidden.
- Neither the homepage clip nor the video button reproduced in Chromium, so both fixes are unconfirmed on an iPhone browser.

**Graphics**
- `CalendarStories`: rebuilt on a shared time grid modelled on the app's calendar.
- `TaskViewsGraphic`: the app's task collection as a list, a board, or a Gantt chart behind its three-icon layout control, with the app's status, priority, and layout icons. `PaperFeatureGraphic` gains an `interactive` option so those controls are exposed as a group.
- `DatabaseViewsGraphic`: the Databases section on switching views shows one database through its three saved-view tabs (all records, board, timeline) on a single control row, drawn after the app's views, in place of a table-only demo. It and the Tasks graphic share `createViewStepper`, which steps through the views while on screen until a tab is clicked.
- Email to task: the drawn card on the Tasks and Email pages is replaced by `TaskContextDemo`, the task replica whose description mentions its source email, document, and channel. Its walkthrough now ends by opening the email beside the task (on a narrow frame it stops on the task). The same demo is used by a blog graphic, which gets the same ending.
- Chat and Email: the agent, inbox, and Signal vs. Noise sections use the site's replicas of the app (the channel demo, the Home inbox, and the email inbox rows under Signal and Noise tabs).
- Docs: the first demo fades into the page instead of ending in a hard edge.

**Copy**
- Tasks, Email, Chat, Docs, Agents, Calls, CRM, and GitHub are reordered so each page's differentiator comes first, with headings retitled around what the section does. Sections whose graphic did not match now use one that does, CRM gains a pipeline section, and the Email CRM section gains a graphic.
- Drive, Databases, Spreadsheets, Calendar, Canvas, Routines, and Skills lead with their main point; Calendar and Databases get plainer hero lines. The Databases page outline labels follow the new se

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/10390)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/components/comparisons/FeatureComparisons.test.tsx`
- `apps/marketing/src/features/marketing/primitives/createViewStepper.test.ts`

## Prior art

_not recorded_
