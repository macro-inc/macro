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
source: enriched
---

# fix(marketing): mobile graphics, clearer page copy, and new art

[#10390](https://github.com/macro-inc/macro/pull/10390), merged 2026-11-12.

## Symptom

Marketing graphics and navigation could crowd or clip on phones, and some benefit page video controls did not start playback.

## Root cause

Several layouts used desktop sizing. `TutorialVideoEmbed` hid the video via a selector while requesting playback in the same tick.

## Fix

Adapt the task card, pricing rows, comparisons, and drawer for phone widths. Drive pre-play video styling from state and update the product graphics and page copy.

## How it was found

_not recorded_

## Prevention

Updated `FeatureComparisons.test.tsx` and `createViewStepper.test.ts`.

## Prior art

None found.
