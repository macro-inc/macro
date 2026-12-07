/** These apps are handled outside the onboarding tools catalog. */
export const ONBOARDING_HIDDEN_TOOLS: ReadonlySet<string> = new Set([
  'gmail',
  'google_calendar',
]);

/** Macro owns GitHub account linking; this entry does not depend on the catalog. */
export const NATIVE_GITHUB_TOOL = {
  slug: 'github',
  name: 'GitHub',
  iconUrl: null,
};

/**
 * Apps shown first, before the native catalog loads, in our preferred browse
 * order. Every one is an app Macro serves natively (its vendor's own MCP
 * server, or GitHub's account link), never through a hosted directory or
 * Macro Connect. Names and icons are the native catalog's
 * (`native_apps.json` in the connectors crate); a test keeps them equal.
 */
export const ONBOARDING_FEATURED_TOOLS: readonly {
  slug: string;
  name: string;
  iconUrl: string | null;
}[] = [
  {
    slug: 'linear',
    name: 'Linear',
    iconUrl: 'https://linear.app/static/apple-touch-icon.png?v=2',
  },
  {
    slug: 'notion',
    name: 'Notion',
    iconUrl: 'https://www.notion.com/front-static/logo-ios.png',
  },
  NATIVE_GITHUB_TOOL,
  // Common startup workflows.
  { slug: 'posthog', name: 'PostHog', iconUrl: null },
  {
    slug: 'stripe',
    name: 'Stripe',
    iconUrl:
      'https://images.stripeassets.com/fzn2n1nzq965/4vVgZi0ZMoEzOhkcv7EVwK/8cce6fdcf2733b2ec8e99548908847ed/favicon.png?w=180&h=180',
  },
  { slug: 'sentry', name: 'Sentry', iconUrl: 'https://sentry.io/favicon.ico' },
  {
    slug: 'airtable_oauth',
    name: 'Airtable',
    iconUrl: 'https://www.airtable.com/favicon.ico',
  },
  // Small-business operations.
  {
    slug: 'monday',
    name: 'monday.com',
    iconUrl:
      'https://cdn.prod.website-files.com/656da6fea306219773d04208/65af6bd6e742d497b5f23f69_645898132bbaac20f1963919_256x256.png',
  },
  {
    slug: 'zendesk',
    name: 'Zendesk',
    iconUrl:
      'https://d1eipm3vz40hy0.cloudfront.net/images/logos/favicons/zendesk-icon-57.png',
  },
  {
    slug: 'calendly_v2',
    name: 'Calendly',
    iconUrl: 'https://calendly.com/media/favicon/apple-touch-icon.png',
  },
  {
    slug: 'trello',
    name: 'Trello',
    iconUrl: 'https://www.trello.com/favicon.ico',
  },
  {
    slug: 'dropbox',
    name: 'Dropbox',
    iconUrl:
      'https://cfl.dropboxstatic.com/static/metaserver/static/images/favicon.ico',
  },
];
