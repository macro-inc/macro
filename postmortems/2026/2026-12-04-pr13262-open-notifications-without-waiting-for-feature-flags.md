---
pr: 13262
title: "fix(notifications): open Notifications without waiting for feature flags"
date: 2026-12-04
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-documents.test.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar-links.test.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/mobile/use-mobile-nav.test.tsx"
  - "apps/web/src/components/app/mobile/use-mobile-nav.ts"
  - "apps/web/src/components/app/sidebar-next/customize-sidebar-modal.test.tsx"
  - "apps/web/src/components/app/sidebar-next/default-page.ts"
  - "apps/web/src/components/app/sidebar-next/nav-items.test.ts"
  - "apps/web/src/components/app/sidebar-next/nav-items.ts"
  - "apps/web/src/components/app/sidebar-next/use-nav-item-gates.ts"
  - "apps/web/src/components/app/use-navigation-unread.test.tsx"
  - "apps/web/src/components/app/use-navigation-unread.ts"
  - "apps/web/src/components/app/use-presence-unread.test.tsx"
  - "apps/web/src/components/app/use-presence-unread.ts"
  - "apps/web/src/features/email-view/queries/email-input-cases.fixtures.ts"
  - "apps/web/src/features/home/queries/home-unread.test.ts"
  - "apps/web/src/features/home/queries/home-unread.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.ts"
  - "apps/web/src/features/notifications-inbox/route-views.test.tsx"
  - "apps/web/src/features/notifications-inbox/route-views.tsx"
  - "apps/web/src/features/notifications-inbox/use-unified-notifications-flag.ts"
  - "apps/web/src/features/onboarding/core/next-target.test.ts"
  - "apps/web/src/features/onboarding/core/next-target.ts"
  - "apps/web/src/lib/constants/defaultRoute.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/queries/channel/unread-presence.test.ts"
  - "apps/web/src/lib/queries/channel/unread-presence.ts"
  - "apps/web/src/routes/BasePath.test.tsx"
  - "apps/web/src/routes/BasePath.tsx"
  - "apps/web/tests/email-e2e/README.md"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: written
---

# fix(notifications): open Notifications without waiting for feature flags

[#13262](https://github.com/macro-inc/macro/pull/13262), opened 2026-12-03.

## Symptom

Opening the app could show Home's Signal/Noise list where Notifications belongs.
The wrong view stayed until the user left and came back.

## Root cause

There were two causes:

- **The flag read off until PostHog answered.** `enable-unified-notifications`
  was fully rolled out, but `useUnifiedNotificationsFlag` returned `enabled`,
  which is false while flags load. Until PostHog answered:
  - the desktop rail had no Notifications item, and `g i` stayed on Home;
  - the dock bell opened Home;
  - `/notifications` stayed blank while it waited for the flag.

  If the flag request failed, the flag stayed off and `/notifications`
  redirected to Home. A client with flags cached from an earlier session, or a
  local override, skipped this.
- **Touch launched on `/home`.** Even with flags loaded, an authenticated touch
  cold start went to `DEFAULT_ROUTE` (`/home`), which on touch renders the
  Signal/Noise list under the bell. Touch has no separate Home button.

## Fix

- The flag is removed, with every flag-off path:
  - the route redirect and the gate that waited for the flag;
  - the rail, customize-sidebar and default-page gates, and the `g i` fallback
    to Home;
  - the dock bell's Home branch;
  - the presence-dot unread mode.
- Opening Notifications no longer waits for PostHog. The inbox still reads
  `enablePasswords` to decide which rows it lists.
- `BasePath` sends an authenticated touch launch to `TOUCH_LAUNCH_ROUTE`
  (`/notifications`), replacing the history entry. Desktop opens the default
  page, the top item of its sidebar.
- `onboardingRedirectPath` treats that launch the same as a launch on Home.

## How it was found

A report that the app sometimes opened on Signal/Noise instead of Notifications.
Reproduced on the base commit in Chromium with touch emulation: a cold start,
with no flags cached from an earlier session.

## Prevention

- `BasePath.test.tsx`: "opens Notifications instead of Home on a touch device"
  expects an authenticated touch launch to go to `TOUCH_LAUNCH_ROUTE`.
- `sidebar-links.test.ts`: "sends g i to Notifications and g h to Home" no
  longer takes a Notifications flag input.
- `next-target.test.ts`: `onboardingRedirectPath('/notifications?step=work')`
  keeps the step, as it does for `/home`. This covers the URL it builds, not
  the launch itself.

The flag-off paths are deleted, not tested: with no flag, there is no off state
to fall back to. The `feature-flags` skill already says to remove a flag soon
after its rollout, for this reason.

## Prior art

- [#6899](https://github.com/macro-inc/macro/pull/6899)
  `postmortems/2026/2026-09-24-pr6899-turn-new-app-views-on-without-waiting-for-posthog.md`:
  a rolled-out flag that waited for PostHog showed the old views on first paint.
- [#7027](https://github.com/macro-inc/macro/pull/7027)
  `postmortems/2026/2026-09-26-pr7027-start-feature-flags-from-posthog-s-cache.md`:
  flags start from PostHog's cache. That doesn't help a first launch, which has
  no cache.
- [#6897](https://github.com/macro-inc/macro/pull/6897)
  `postmortems/2026/2026-09-24-pr6897-stop-the-production-load-flash-when-posthog-flags.md`:
  a flag arriving after the first paint swapped views mid-load.

Pattern: a rolled-out flag still hides its feature until PostHog answers. Remove
it, or default it on, instead of waiting for PostHog.
