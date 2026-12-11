import type { CatalogApp } from '@queries/connectors';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  useAgentProviderItem,
  useGithubItem,
  useGranolaItem,
} from './integration-items';
import { IntegrationItemRow } from './integrations-list';
import type { Capability, ConnectionsModel } from './model';

const mocks = vi.hoisted(() => ({
  catalog: new Map<string, CatalogApp>(),
  catalogLoaded: true,
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false, loading: false }),
}));
vi.mock('@queries/connectors', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/connectors')>()),
  useConnectorCatalogAppsQuery: () => ({
    get isSuccess() {
      return mocks.catalogLoaded;
    },
    get data() {
      return mocks.catalogLoaded ? mocks.catalog : undefined;
    },
  }),
  useRemoveConnectorMutation: () => ({ mutate: vi.fn(), isPending: false }),
}));
vi.mock('@core/connectors/connect-action', () => ({
  createConnectAction: () => ({ connect: vi.fn(), busy: () => false }),
}));
vi.mock('../GitHub', () => ({
  GITHUB_APP_INSTALL_URL: 'https://github.com/apps/macro',
  useGithubAccountLink: () => ({
    linked: () => false,
    username: () => undefined,
  }),
}));
vi.mock('./view-state', () => ({
  useConnectionsView: () => ({ openProvider: vi.fn() }),
}));
vi.mock('./import-action', () => ({
  ImportAction: (props: { name: string }) => (
    <button>Import {props.name}</button>
  ),
}));
vi.mock('../../granola-connect/primitives/create-granola-connection', () => ({
  createGranolaConnection: () => ({
    status: () => 'available',
    source: () => undefined,
    syncs: () => false,
    connect: vi.fn(),
    disconnect: vi.fn(),
    connecting: () => false,
    disconnecting: () => false,
  }),
}));

function entry(slug: string, overrides: Partial<CatalogApp> = {}): CatalogApp {
  return {
    key: `app/${slug}`,
    slug,
    name: slug,
    categories: [],
    products: [],
    availability: 'available',
    source: 'macro',
    ...overrides,
  };
}

const empty: ConnectionsModel = { capabilities: [], leftovers: [] };

function githubRow(model: ConnectionsModel = empty) {
  render(() => <IntegrationItemRow item={useGithubItem(() => model)} />);
}

function linearRow(model: ConnectionsModel = empty) {
  render(() => (
    <IntegrationItemRow item={useAgentProviderItem(() => model, 'linear')} />
  ));
}

function providerCell(): string {
  return screen.getAllByRole('cell')[1].textContent ?? '';
}

beforeEach(() => {
  mocks.catalog = new Map();
  mocks.catalogLoaded = true;
});
afterEach(cleanup);

describe('a featured row the user hasn’t connected', () => {
  it('shows the catalog’s outage on GitHub and keeps Connect', () => {
    mocks.catalog.set(
      'github',
      entry('github', { notices: [{ kind: 'outage' }] })
    );
    githubRow();
    expect(
      screen.getByText('GitHub is having problems right now. Calls may fail.')
    ).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Connect GitHub' })).toBeTruthy();
  });

  it('greys an unavailable GitHub, with its copy and no Connect', () => {
    mocks.catalog.set(
      'github',
      entry('github', { availability: 'unavailable' })
    );
    githubRow();
    expect(
      screen.getByText('GitHub can’t be connected right now.')
    ).toBeTruthy();
    expect(screen.getAllByText('Unavailable').length).toBeGreaterThan(0);
    expect(screen.queryByRole('button', { name: 'Connect GitHub' })).toBeNull();
  });

  it('greys an app an outage stops, with no Connect or Import', () => {
    mocks.catalog.set(
      'linear',
      entry('linear', {
        availability: 'unavailable',
        notices: [{ kind: 'outage' }],
      })
    );
    linearRow();
    expect(
      screen.getAllByText('Temporarily unavailable').length
    ).toBeGreaterThan(0);
    expect(screen.queryByRole('button', { name: /Connect/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Import/ })).toBeNull();
  });

  it('names the catalog entry’s provider before connecting', () => {
    mocks.catalog.set('linear', entry('linear', { source: 'nango' }));
    linearRow();
    expect(providerCell()).toBe('Nango');
    expect(screen.getByRole('button', { name: 'Connect Linear' })).toBeTruthy();
  });

  it('with no catalog entry, has no provider and no Connect', () => {
    linearRow();
    expect(providerCell()).toBe('');
    expect(
      screen.getByText('Linear can’t be connected right now.')
    ).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Connect/ })).toBeNull();
  });

  it('with no catalog entry for Granola, offers no Connect', () => {
    render(() => <IntegrationItemRow item={useGranolaItem()} />);
    expect(providerCell()).toBe('');
    expect(
      screen.queryByRole('button', { name: 'Connect Granola' })
    ).toBeNull();
  });

  it('keeps Connect while the catalog loads', () => {
    mocks.catalogLoaded = false;
    linearRow();
    expect(screen.getByRole('button', { name: 'Connect Linear' })).toBeTruthy();
  });
});

describe('a featured row the user holds', () => {
  const linear: Capability = {
    id: 'linear-ai',
    provider: 'linear',
    title: 'Linear',
    outcome: '',
    account: 'Linear',
    status: 'connected',
    key: 'app/linear',
    importAvailable: false,
    needsMoreAccess: false,
    surfaces: { mcp: true, api: false },
    notices: [{ kind: 'upgradeAvailable' }],
    connectable: true,
    source: 'composio',
  };

  it('shows the connection’s notices and source, not the catalog’s', () => {
    mocks.catalog.set(
      'linear',
      entry('linear', { availability: 'unavailable', source: 'nango' })
    );
    linearRow({ capabilities: [linear], leftovers: [] });
    expect(providerCell()).toBe('Composio');
    expect(
      screen.queryByText('Linear can’t be connected right now.')
    ).toBeNull();
    expect(screen.getByRole('button', { name: 'Manage Linear' })).toBeTruthy();
  });
});
