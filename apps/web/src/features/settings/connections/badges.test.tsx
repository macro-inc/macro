import { bundledAppIcon } from '@core/connectors/app-icons';
import type { CatalogApp } from '@queries/connectors';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { catalogKinds } from './catalog-rows';
import { agentProviderDisplay } from './integration-items';
import { type IntegrationKind, IntegrationListRow } from './integrations-list';
import { leftoverAppKinds } from './leftover-row';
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
    products: [],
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
      status="available"
    />
  ));
  return screen
    .queryAllByTitle(/Agents use it/)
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
    notices: [],
    connectable: true,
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

  it('keep mcp for an app whose catalog says nothing (Macro’s own)', () => {
    expect(catalogKinds(entry('github'))).toEqual(['mcp']);
  });

  it('badge a connected app by its surfaces', () => {
    const apiOnly = { mcp: false, api: true };
    expect(leftoverAppKinds(apiOnly)).toEqual(['api']);
    expect(leftoverAppKinds({ mcp: true, api: true })).toEqual(['mcp', 'api']);
  });

  it('render one uppercase chip per kind', () => {
    expect(badges(['api'])).toEqual(['API']);
    cleanup();
    expect(badges(['mcp', 'api'])).toEqual(['MCP', 'API']);
  });

  it('put only MCP and API chips beside the name, never native or Beta', () => {
    const { container } = render(() => (
      <IntegrationListRow
        icon={null}
        name="Outlook"
        description=""
        status="available"
        provider={{ source: 'macro', subject: { app: 'Outlook' } }}
      />
    ));
    expect(container.querySelectorAll('[data-kind]')).toHaveLength(0);
    const text = container.textContent ?? '';
    expect(text).not.toMatch(/native|beta/i);
    expect(text).toContain('Macro');
  });

  it('name and badge a held featured app as its connector provider', () => {
    const notionApi = held('Notion API', { mcp: false, api: true });
    expect(agentProviderDisplay('notion', notionApi)).toEqual({
      name: 'Notion API',
      kind: ['api'],
    });
    // Not held, Macro's featured row stays.
    expect(agentProviderDisplay('notion', undefined)).toEqual({
      name: 'Notion',
      kind: ['mcp'],
    });
  });

  it('give a connector provider for one surface of an app that app’s logo', () => {
    expect(bundledAppIcon('notion-mcp')).toBe(bundledAppIcon('notion'));
    expect(bundledAppIcon('notion-api')).toBe(bundledAppIcon('notion'));
    expect(bundledAppIcon('notion')).toBeDefined();
    expect(bundledAppIcon('acme-mcp')).toBeUndefined();
  });
});
