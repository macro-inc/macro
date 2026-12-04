---
pr: 7907
title: "fix(theme): complete cream website and onboarding"
date: 2026-10-12
area: "theme"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/index.html"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/app/components/base/BaseSection.tsx"
  - "apps/marketing/src/app/components/featureGraphics/CallsGraphics.tsx"
  - "apps/marketing/src/app/components/featureGraphics/ChannelsGraphics.tsx"
  - "apps/marketing/src/app/components/featureGraphics/CrmGraphics.tsx"
  - "apps/marketing/src/app/components/featureGraphics/DocumentsGraphics.tsx"
  - "apps/marketing/src/app/components/featureGraphics/EmailGraphics.tsx"
  - "apps/marketing/src/app/components/featureGraphics/TasksGraphics.tsx"
  - "apps/marketing/src/app/components/sections/AiFeatureSection.tsx"
  - "apps/marketing/src/app/components/sections/EmailFilteringSection.tsx"
  - "apps/marketing/src/app/components/sections/HomeDesktopFeatureCarousel.tsx"
  - "apps/marketing/src/app/components/sections/HomeMobileFeatureCarousel.tsx"
  - "apps/marketing/src/app/components/sections/LoopsFeatureSection.tsx"
  - "apps/marketing/src/app/components/sections/MigrationPathSelector.tsx"
  - "apps/marketing/src/app/components/sections/MigrationPaths.tsx"
  - "apps/marketing/src/app/components/sections/SectionBento.tsx"
  - "apps/marketing/src/app/components/sections/SectionCta.tsx"
  - "apps/marketing/src/app/components/sections/SectionDesyncCaseStudy.tsx"
  - "apps/marketing/src/app/components/sections/SectionEngineers.tsx"
  - "apps/marketing/src/app/components/sections/SectionExtensibility.tsx"
  - "apps/marketing/src/app/components/sections/SectionFeatureGrid.tsx"
  - "apps/marketing/src/app/components/sections/SectionFeatureLite.tsx"
  - "apps/marketing/src/app/components/sections/SectionFinalCta.tsx"
  - "apps/marketing/src/app/components/sections/SectionHero.tsx"
  - "apps/marketing/src/app/components/sections/SectionHomeBlog.tsx"
  - "apps/marketing/src/app/components/sections/SectionHomeSocialProof.tsx"
  - "apps/marketing/src/app/components/sections/SectionPlan.tsx"
  - "apps/marketing/src/app/components/sections/SectionProblem.tsx"
  - "apps/marketing/src/app/components/sections/TasksAutopilot.tsx"
  - "apps/marketing/src/app/components/sections/TasksLifecycle.tsx"
  - "apps/marketing/src/app/main/App.tsx"
  - "apps/marketing/src/app/main/index.css"
  - "apps/marketing/src/app/routes/RouteAgents.css"
  - "apps/marketing/src/app/routes/RouteAgents.tsx"
  - "apps/marketing/src/app/routes/RouteCalls.tsx"
  - "apps/marketing/src/app/routes/RouteChannels.tsx"
  - "apps/marketing/src/app/routes/RouteDemo.tsx"
  - "apps/marketing/src/app/routes/RouteDocuments.tsx"
  - "apps/marketing/src/app/routes/RouteDownload.css"
  - "apps/marketing/src/app/routes/RouteGithub.tsx"
  - "apps/marketing/src/app/routes/RouteJobs.tsx"
  - "apps/marketing/src/app/routes/RouteMigrate.tsx"
  - "apps/marketing/src/app/routes/RouteMobileSignup.tsx"
  - "apps/marketing/src/app/routes/RouteMobileSignupSent.tsx"
  - "apps/marketing/src/app/routes/RoutePartners.css"
  - "apps/marketing/src/app/routes/RoutePartners.tsx"
  - "apps/marketing/src/app/routes/RoutePricing.tsx"
  - "apps/marketing/src/app/routes/RouteStartups.css"
  - "apps/marketing/src/app/routes/RouteStartups.tsx"
  - "apps/marketing/src/app/routes/RouteTasks.css"
  - "apps/marketing/src/app/routes/partners-hero.css"
  - "apps/marketing/src/features/marketing/components/FeaturePage.tsx"
  - "apps/marketing/src/features/marketing/components/HomepageOpenSource.tsx"
  - "apps/marketing/src/features/marketing/components/HomepagePullRequest.tsx"
  - "apps/marketing/src/features/marketing/components/animateDemoEntrance.ts"
  - "apps/marketing/src/features/marketing/components/animateOpenSource.test.ts"
  - "apps/marketing/src/features/marketing/components/animateOpenSource.ts"
  - "apps/marketing/src/features/marketing/components/email/email-hero.css"
  - "apps/marketing/src/features/marketing/components/feature-page.css"
  - "apps/marketing/src/features/marketing/components/homepage-closing-content.css"
  - "apps/marketing/src/features/marketing/components/homepage-collaborative-doc.css"
  - "apps/marketing/src/features/marketing/components/homepage-github.css"
  - "apps/marketing/src/features/marketing/components/homepage-open-source.css"
  - "apps/marketing/src/features/marketing/components/homepage-unification.css"
  - "apps/marketing/src/features/marketing/components/pricing/savings-calculator.css"
  - "apps/marketing/src/features/marketing/components/product/product-page.css"
  - "apps/marketing/src/features/marketing/components/sales/DemoBookingEmbed.tsx"
  - "apps/marketing/src/features/marketing/components/sales/sales-calculator.css"
  - "apps/marketing/src/features/marketing/components/site-navigation.css"
  - "apps/marketing/src/features/marketing/components/workspace-story.css"
  - "apps/marketing/src/features/marketing/components/workspace/dummy-workspace.css"
  - "apps/marketing/src/features/marketing/views/SalesPage.tsx"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "apps/marketing/src/features/setup/preview.tsx"
  - "apps/marketing/src/features/setup/sitePalette.ts"
  - "apps/marketing/src/routes/posts/entries/code-reviews-report/CodeReviewsReport.css"
  - "apps/marketing/src/routes/posts/post-reading.css"
  - "apps/marketing/src/routes/posts/posts-index.css"
  - "apps/marketing/src/routes/posts/posts-shell.css"
  - "apps/marketing/src/ui/components/Avatar.tsx"
  - "apps/marketing/src/ui/components/SendButton.tsx"
  - "apps/marketing/start.html"
  - "apps/web/src/features/onboarding/browser-test/README.md"
  - "apps/web/src/features/onboarding/browser-test/fixture-keys.ts"
  - "apps/web/src/features/onboarding/browser-test/fixture.tsx"
  - "apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts"
  - "apps/web/src/features/onboarding/components/controls.tsx"
  - "apps/web/src/features/onboarding/components/onboarding-shell.tsx"
  - "apps/web/src/features/onboarding/components/onboarding.css"
  - "apps/web/src/features/onboarding/components/plan-comparison.tsx"
  - "apps/web/src/features/onboarding/components/tool-tile.tsx"
  - "apps/web/src/features/onboarding/components/workspace-intro.tsx"
  - "apps/web/src/features/onboarding/components/workspace-texture.tsx"
  - "apps/web/src/features/onboarding/core/plan-comparison.ts"
  - "apps/web/src/features/onboarding/views/onboarding-flow-view.tsx"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: enriched
---

# fix(theme): complete cream website and onboarding

[#7907](https://github.com/macro-inc/macro/pull/7907), merged 2026-10-12.

## Symptom

Several public site pages stayed dark under a light system preference, and some demo text was unreadable on cream surfaces.

## Root cause

The public site did not apply the palette consistently across entry points and navigation. Some demos and the app onboarding used colors fixed to a theme.

## Fix

The public HTML entries and shared routing apply the selected palette at first paint and navigation. Demo surfaces and app onboarding use theme-aware colors, with light and dark fixture overrides.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyHomepage.ts` exercises dark and light schemes. `apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts` covers the real onboarding fixture.

## Prior art

None found.
