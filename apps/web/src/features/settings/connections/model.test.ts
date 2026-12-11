import type { Connector, ConnectorStatus } from '@queries/connectors';
import { describe, expect, it } from 'vitest';
import { capabilityFor, toConnectionsModel } from './model';

function app(
  slug: string,
  status: ConnectorStatus = 'connected',
  overrides: Partial<Connector> = {}
): Connector {
  return {
    key: `app/${slug}`,
    target: { type: 'app', slug },
    name: `${slug} account`,
    status,
    connectable: true,
    mcp: true,
    api: false,
    importAvailable: false,
    source: 'macro',
    ...overrides,
  };
}

function server(
  url: string,
  status: ConnectorStatus = 'connected',
  name = 'My server',
  overrides: Partial<Connector> = {}
): Connector {
  return {
    key: `server/${btoa(url).replace(/=+$/, '')}`,
    target: { type: 'server', url },
    name,
    status,
    connectable: true,
    mcp: true,
    api: false,
    importAvailable: false,
    source: 'custom',
    ...overrides,
  };
}

describe('toConnectionsModel', () => {
  it.each([
    ['connected', 'connected'],
    ['disabled', 'off'],
    ['needsReauth', 'action-required'],
    ['notConnected', 'not-connected'],
  ] as const)('shows the server status %s as %s', (status, shown) => {
    const model = toConnectionsModel([
      app('linear', status),
      app('posthog', status),
      server('https://mcp.example.com/mcp', status),
    ]);
    expect(capabilityFor(model, 'linear')?.status).toBe(shown);
    expect(model.leftovers.map((row) => row.status)).toEqual([shown, shown]);
  });

  it('makes Slack one row with the status the server gave it', () => {
    // The server folds `slack` and `slack_v2` into one app; a disabled
    // `slack` never hides a usable `slack_v2` here (section 2, rule 4).
    const model = toConnectionsModel([app('slack', 'connected')]);
    expect(model.capabilities).toEqual([
      expect.objectContaining({
        provider: 'slack',
        key: 'app/slack',
        account: 'slack account',
        status: 'connected',
      }),
    ]);
    expect(model.leftovers).toEqual([]);
  });

  it('keeps whether a featured connection can be connected again', () => {
    const model = toConnectionsModel([
      app('slack', 'needsReauth', { connectable: false }),
    ]);
    expect(model.capabilities).toEqual([
      expect.objectContaining({ provider: 'slack', connectable: false }),
    ]);
  });

  it('lists featured apps as capabilities and everything else as leftovers', () => {
    const model = toConnectionsModel([
      app('github'),
      app('notion', 'connected', { importAvailable: true }),
      app('stripe', 'disabled'),
      server('https://mcp.example.com/mcp/', 'notConnected', 'Example'),
    ]);
    expect(model.capabilities.map((row) => row.provider)).toEqual([
      'github',
      'notion',
    ]);
    expect(capabilityFor(model, 'notion')?.importAvailable).toBe(true);
    expect(capabilityFor(model, 'linear')).toBeUndefined();
    expect(model.leftovers).toEqual([
      {
        kind: 'app',
        id: 'app/stripe',
        key: 'app/stripe',
        title: 'stripe account',
        appSlug: 'stripe',
        status: 'off',
        importAvailable: false,
        needsMoreAccess: false,
        surfaces: { mcp: true, api: false },
        connectable: true,
        notices: [],
        source: 'macro',
      },
      {
        kind: 'server',
        id: server('https://mcp.example.com/mcp/').key,
        key: server('https://mcp.example.com/mcp/').key,
        title: 'Example',
        subtitle: 'mcp.example.com/mcp',
        status: 'not-connected',
        notices: [],
        source: 'custom',
        host: 'mcp.example.com',
        auth: undefined,
      },
    ]);
  });

  it('keeps a connection that can no longer be made, with what the server says', () => {
    const model = toConnectionsModel([
      app('gmail', 'connected', {
        connectable: false,
        notices: [{ kind: 'mustReconnect' }],
      }),
    ]);
    expect(model.leftovers).toEqual([
      expect.objectContaining({
        kind: 'app',
        appSlug: 'gmail',
        status: 'action-required',
        connectable: false,
        notices: [{ kind: 'mustReconnect', message: undefined }],
      }),
    ]);
  });

  it('shows a native Linear server as a server added by URL', () => {
    // A native row counts as an app only at the app's overlay address; the
    // server lists any other as a server, whatever it points at (rule 5).
    const model = toConnectionsModel([
      server('https://mcp.linear.app/mcp', 'connected', 'Linear'),
    ]);
    expect(capabilityFor(model, 'linear')).toBeUndefined();
    expect(model.leftovers).toEqual([
      expect.objectContaining({ kind: 'server', title: 'Linear' }),
    ]);
  });

  it('carries the catalog’s notices on each connection', () => {
    const model = toConnectionsModel([
      app('notion', 'connected', {
        notices: [
          { kind: 'outage', message: null },
          { kind: 'upgradeAvailable' },
        ],
      }),
      app('stripe', 'connected', {
        notices: [{ kind: 'outage', message: 'Stripe is slow.' }],
      }),
    ]);
    expect(capabilityFor(model, 'notion')?.notices).toEqual([
      { kind: 'outage', message: undefined },
      { kind: 'upgradeAvailable', message: undefined },
    ]);
    // An outage or a nudge leaves the status as the server gave it.
    expect(capabilityFor(model, 'notion')?.status).toBe('connected');
    expect(model.leftovers).toEqual([
      expect.objectContaining({
        appSlug: 'stripe',
        status: 'connected',
        notices: [{ kind: 'outage', message: 'Stripe is slow.' }],
      }),
    ]);
  });

  it.each(['connected', 'disabled', 'needsReauth'] as const)(
    'shows a %s connection that must reconnect as needing action',
    (status) => {
      const mustReconnect = { notices: [{ kind: 'mustReconnect' as const }] };
      const model = toConnectionsModel([
        app('linear', status, mustReconnect),
        app('stripe', status, mustReconnect),
      ]);
      expect(capabilityFor(model, 'linear')?.status).toBe('action-required');
      expect(model.leftovers[0]?.status).toBe('action-required');
    }
  );

  it('carries custom server auth metadata onto server leftovers', () => {
    const model = toConnectionsModel([
      server('https://mcp.example.com/bearer', 'connected', 'Bearer Server', {
        auth: { type: 'apiKey' },
      }),
      server('https://mcp.example.com/header', 'connected', 'Header Server', {
        auth: { type: 'apiKey', headerName: 'X-API-Key' },
      }),
      server('https://mcp.example.com/oauth', 'notConnected', 'OAuth Server', {
        auth: { type: 'oauth' },
      }),
    ]);

    expect(model.leftovers).toEqual([
      expect.objectContaining({
        kind: 'server',
        title: 'Bearer Server',
        status: 'connected',
        auth: { type: 'apiKey' },
      }),
      expect.objectContaining({
        kind: 'server',
        title: 'Header Server',
        status: 'connected',
        auth: { type: 'apiKey', headerName: 'X-API-Key' },
      }),
      expect.objectContaining({
        kind: 'server',
        title: 'OAuth Server',
        status: 'not-connected',
        auth: { type: 'oauth' },
      }),
    ]);
  });

  it('leaves a connection with no notices exactly as before', () => {
    const model = toConnectionsModel([
      app('linear'),
      app('stripe', 'disabled'),
    ]);
    expect(capabilityFor(model, 'linear')?.notices).toEqual([]);
    expect(capabilityFor(model, 'linear')?.status).toBe('connected');
    expect(model.leftovers[0]).toEqual(
      expect.objectContaining({ status: 'off', notices: [] })
    );
  });
});
