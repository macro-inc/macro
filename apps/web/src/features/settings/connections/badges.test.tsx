import { bundledAppIcon } from '@core/connectors/app-icons';
import type { CatalogApp } from '@queries/connectors';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { catalogKinds } from './catalog-rows';
import { agentProviderDisplay } from './integration-items';
import { type IntegrationKind, IntegrationListRow } from './integrations-list';
import { leftoverAppKinds, leftoverCategories } from './leftover-row';
import type { Capability } from './model';

// catalog-rows pulls in the import flags, which read PostHog.
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false, loading: false }),
}));

function entry(slug: string, surfaces?: CatalogApp['surfaces']): CatalogApp {
  return {
    key: `app/${slug}`,
    slug,
    name: slug,
    categories: [],
    surfaces,
    availability: 'available',
    source: 'macro',
  };
}

function badges(kind: readonly IntegrationKind[]): string[] {
  render(() => (
    <IntegrationListRow
      icon={null}
      name="Row"
      kind={kind}
      description=""
      categories={[]}
      status="available"
    />
  ));
  return screen
    .getAllByTitle(/Built into Macro|Agents use it/)
    .map((badge) => badge.textContent ?? '');
}

function held(account: string, surfaces: Capability['surfaces']): Capability {
  return {
    id: 'notion-ai',
    provider: 'notion',
    title: 'Notion',
    outcome: '',
    account,
    status: 'connected',
    key: 'app/notion',
    importAvailable: false,
    needsMoreAccess: false,
    surfaces,
    source: 'macro',
  };
}

afterEach(cleanup);

describe('integration badges', () => {
  it('badge a connector provider by what it offers', () => {
    expect(
      catalogKinds(entry('notion-mcp', { mcp: true, api: false }))
    ).toEqual(['mcp']);
    expect(
      catalogKinds(entry('notion-api', { mcp: false, api: true }))
    ).toEqual(['api']);
    expect(catalogKinds(entry('linear', { mcp: true, api: true }))).toEqual([
      'mcp',
      'api',
    ]);
  });

  it('keep mcp for an app whose catalog says nothing (flag off, Macro’s own)', () => {
    expect(catalogKinds(entry('github'))).toEqual(['mcp']);
  });

  it('badge a connected app by its surfaces only on the connector service', () => {
    const apiOnly = { mcp: false, api: true };
    expect(leftoverAppKinds(apiOnly, true)).toEqual(['api']);
    expect(leftoverAppKinds({ mcp: true, api: true }, true)).toEqual([
      'mcp',
      'api',
    ]);
    expect(leftoverAppKinds(apiOnly, false)).toEqual(['mcp']);
  });

  it('render one badge per kind', () => {
    expect(badges(['api'])).toEqual(['api']);
    cleanup();
    expect(badges(['mcp', 'api'])).toEqual(['mcp', 'api']);
  });

  it('name, badge and file a held featured app as its connector provider', () => {
    const notionApi = held('Notion API', { mcp: false, api: true });
    const filed = ['Productivity', 'Documents & Files'];
    expect(agentProviderDisplay('notion', notionApi, true, filed)).toEqual({
      name: 'Notion API',
      kind: ['api'],
      categories: filed,
    });
    // Off the connector service, Macro's featured row stays.
    const featured = {
      name: 'Notion',
      kind: ['mcp'],
      categories: ['Docs', 'Agent tools'],
    };
    expect(agentProviderDisplay('notion', notionApi, false, filed)).toEqual(
      featured
    );
    expect(agentProviderDisplay('notion', undefined, true, filed)).toEqual(
      featured
    );
  });

  it('keep a connected app filed as the catalog files it', () => {
    const app = {
      kind: 'app' as const,
      id: 'app/notion-mcp',
      key: 'app/notion-mcp',
      title: 'Notion',
      appSlug: 'notion-mcp',
      status: 'connected' as const,
      importAvailable: false,
      needsMoreAccess: false,
      surfaces: { mcp: true, api: false },
      temporarilyUnavailable: false,
      source: 'macro' as const,
    };
    expect(leftoverCategories(app, ['Productivity'])).toEqual(['Productivity']);
    expect(leftoverCategories(app)).toEqual(['Agent tools']);
  });

  it('give a connector provider for one surface of an app that app’s logo', () => {
    expect(bundledAppIcon('notion-mcp')).toBe(bundledAppIcon('notion'));
    expect(bundledAppIcon('notion-api')).toBe(bundledAppIcon('notion'));
    expect(bundledAppIcon('notion')).toBeDefined();
    expect(bundledAppIcon('acme-mcp')).toBeUndefined();
  });
});
