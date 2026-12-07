import { describe, expect, it } from 'vitest';
import { orderOnboardingTools } from './tools';

const tools = (slugs: string[]) => slugs.map((slug) => ({ slug }));

describe('onboarding tool ordering', () => {
  it('puts the pinned apps, startup apps, and business apps before the rest', () => {
    expect(
      orderOnboardingTools(
        tools([
          'webflow',
          'paypal',
          'calendly_v2',
          'stripe',
          'notion',
          'posthog',
          'linear',
          'github',
          'trello',
          'unknown_app',
        ])
      ).map((tool) => tool.slug)
    ).toEqual([
      'linear',
      'notion',
      'github',
      'posthog',
      'stripe',
      'calendly_v2',
      'trello',
      'webflow',
      'paypal',
      'unknown_app',
    ]);
  });

  it('deduplicates promoted apps and later pages, and hides only excluded Google apps', () => {
    expect(
      orderOnboardingTools(
        tools([
          'sentry',
          'linear',
          'stripe',
          'gmail',
          'google_sheets',
          'google_drive',
          'google_calendar',
          'sentry',
          'linear',
          'stripe',
          'mysql',
          'mysql',
        ])
      ).map((tool) => tool.slug)
    ).toEqual([
      'linear',
      'stripe',
      'sentry',
      'google_sheets',
      'google_drive',
      'mysql',
    ]);
  });
});
