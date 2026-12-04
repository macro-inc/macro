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
source: backfilled
---

# fix(theme): complete cream website and onboarding

[#7907](https://github.com/macro-inc/macro/pull/7907), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Visitors using a light system theme now get a consistent cream palette across the public website, product pages, blog, signup introduction, and sample workspace. Previously, several subpages stayed dark and some demo text inherited dark-mode colors, leaving content unreadable on cream surfaces.

Raised panels are brighter than the page, sent and received messages have distinct warm fills, and enabled send actions retain readable icons. The homepage constellation uses translucent glass over a diffuse, textured color field with softer rims and no clipped gradient. The original missing Cursor reply is restored, and audit-log text has the correct hierarchy.

Scroll transitions hold the constellation for an additional 50–100 pixels and fade the bubbles smoothly while preserving the existing travel distance. The embedded homepage sidebar no longer captures page scrolling. Explicit `?theme=cream` and `?theme=dark` overrides remain supported, and shared route handling applies the palette on navigation and first paint.

The real app onboarding now follows the app's light/dark setting: cream backgrounds, black headings, brighter ivory forms and integration tiles, and theme-aware workspace and feature previews. The local real-view fixture supports cream/dark overrides that survive simulated redirects. Plan comparison prices use compact `/usr/mo` units, and the Free branding label omits “footer” to reduce wrapping. No account, connection, team, or billing behavior changes.

Validation:
- 312 tests passed across 48 test files using the bundled native arm64 Node runtime. Bun's test workers consumed excessive memory; the native Node run passed.
- Marketing TypeScript check and `just check` passed.
- Full production build, prerendering, homepage hydration checks, standalone boundary checks, and SEO validation passed.
- Browser review covered the homepage and 34 subpages at desktop and mobile widths in cream mode; checked bubbles, text colors, raised surfaces, send icons, and mobile wrapping.
- Light/dark browser checks confirmed the restored Cursor reply; scroll checks confirmed smooth reversible handoff and page scrolling over the embedded sidebar.
- Onboarding: all 18 browser tests passed, including all eight steps in cream/dark at 1440px and 390px, simulated OAuth palette persistence, and system-theme changes without resetting the step or accent.
- Web TypeScript check and repository `just check` passed. Real onboarding screens were visually reviewed on desktop and mobile using the fake-backend fixture.

Latest refinements add 15 to cream slab font weights across the website and onboarding, hide the Pearl accent in cream onboarding, strengthen its grain, and remove the outer onboarding frame. Product walkthroughs use brighter ivory panels and a soft border; the shared dark-page background strip and clipped document shadow are fixed. The partners hero uses a responsive text/video layout, simpler calls to action, aligned steps, and a spaced closing section.

Th

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/7907)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/marketing/components/animateOpenSource.test.ts`
- `apps/web/src/features/onboarding/browser-test/README.md`
- `apps/web/src/features/onboarding/browser-test/fixture-keys.ts`
- `apps/web/src/features/onboarding/browser-test/fixture.tsx`
- `apps/web/src/features/onboarding/browser-test/onboarding.browser.e2e.ts`

## Prior art

_not recorded_
