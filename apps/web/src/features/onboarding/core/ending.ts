import { DEFAULT_ROUTE } from '@app/constants/defaultRoute';
import type { AppHandoff } from './app-handoff';

/** What a finished onboarding shows before (or instead of) entering the app. */
export type OnboardingEnding =
  | { t: 'app'; handoff: AppHandoff }
  | { t: 'desktop'; target: string };

/**
 * How a finished onboarding ends: a sign-up the native app started hands
 * its session back to the app, whether it just finished or was finished
 * before this load (a reload, or a phone evicting the tab), unless a deep
 * link (an invite to accept, an agent's setup) comes first, as on the
 * sign-in page. Otherwise a phone browser that just finished sees "Macro is
 * better on desktop". `undefined` enters the web app at the target.
 */
export function onboardingEnding(input: {
  target: string;
  appHandoff: AppHandoff | undefined;
  /** Onboarding finished on this load in a phone's browser. */
  phoneBrowserJustFinished: boolean;
}): OnboardingEnding | undefined {
  if (input.appHandoff && input.target === DEFAULT_ROUTE)
    return { t: 'app', handoff: input.appHandoff };
  if (input.phoneBrowserJustFinished)
    return { t: 'desktop', target: input.target };
  return undefined;
}
