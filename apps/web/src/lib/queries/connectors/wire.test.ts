// The web's connector types are generated from the server's OpenAPI document,
// which utoipa derives from the Rust types; serde decides what the server
// actually sends. These tests pin the two together: the JSON below is what
// `crates/integrations/integrations/inbound/src/dto/test.rs` asserts the Rust types
// serialize to. Each literal must satisfy the generated type (checked by the
// type checker), and each schema in openapi.json must name exactly its keys.
import type {
  CatalogNotice,
  CatalogPage,
  Connector,
  ConnectorNotice,
  ConnectStep,
  ServerAuth,
} from '@service-cognition/generated/schemas';
import openapi from '@service-cognition/openapi.json' with { type: 'json' };
import { describe, expect, it } from 'vitest';

const SERVER_AUTH_OAUTH = {
  type: 'oauth',
} as const satisfies ServerAuth;

const SERVER_AUTH_API_KEY = {
  type: 'apiKey',
  headerName: 'X-API-Key',
} as const satisfies ServerAuth;

const APP_CONNECTOR = {
  key: 'app/linear',
  target: { type: 'app', slug: 'linear' },
  name: 'Linear',
  status: 'needsReauth',
  connectable: true,
  mcp: true,
  api: true,
  importAvailable: true,
  needsMoreAccess: true,
  notices: [
    { kind: 'outage', message: 'Linear is slow today.' },
    { kind: 'upgradeAvailable' },
  ],
  source: 'nango',
  iconUrl: 'https://linear.app/icon.png',
  auth: SERVER_AUTH_API_KEY,
} as const satisfies Connector;

const MUST_RECONNECT = {
  kind: 'mustReconnect',
} as const satisfies ConnectorNotice;

const SERVER_TARGET = {
  type: 'server',
  url: 'https://mcp.example.com/mcp',
} as const satisfies Connector['target'];

const OPEN_URL = {
  type: 'openUrl',
  url: 'https://connect.example.com/start?x=1',
} as const satisfies ConnectStep;

const EMBEDDED_DIALOG = {
  type: 'embeddedDialog',
  token: 'ctok_1',
  expiresAt: '2026-11-22T00:00:00Z',
  link: 'https://connect.example.com/link',
} as const satisfies ConnectStep;

const NANGO_CONNECT = {
  type: 'nangoConnect',
  token: 'nc_1',
  expiresAt: '2026-12-08T12:30:00Z',
  link: 'https://connect.nango.dev/?session_token=nc_1',
} as const satisfies ConnectStep;

const CATALOG_PAGE = {
  apps: [
    {
      key: 'app/linear',
      slug: 'linear',
      name: 'Linear',
      description: null,
      iconUrl: null,
      categories: [],
      products: [],
      surfaces: { mcp: true, api: true },
      availability: 'available',
      notices: [{ kind: 'outage', message: 'Down for a bit.' }],
      source: 'nango',
    },
  ],
  nextCursor: null,
  incomplete: false,
} as const satisfies CatalogPage;

const UNAVAILABLE_NOTICE = {
  kind: 'unavailable',
} as const satisfies CatalogNotice;

const UNAVAILABLE_APP = {
  ...CATALOG_PAGE.apps[0],
  availability: 'unavailable',
  notices: [UNAVAILABLE_NOTICE],
} as const satisfies CatalogPage['apps'][number];

type Schema = {
  enum?: string[];
  properties?: Record<string, unknown>;
  oneOf?: Schema[];
};

function schema(name: string): Schema {
  const schemas = openapi.components.schemas as unknown as Record<
    string,
    Schema | undefined
  >;
  const found = schemas[name];
  if (!found) throw new Error(`openapi.json has no ${name} schema`);
  return found;
}

const keys = (value: object) => Object.keys(value).sort();
const propertyKeys = (value: Schema) =>
  Object.keys(value.properties ?? {}).sort();

describe('the generated connector types match what the server sends', () => {
  it('Connector', () => {
    expect(propertyKeys(schema('Connector'))).toEqual(keys(APP_CONNECTOR));
  });

  it('ServerAuth, OAuth and API key', () => {
    expect(schema('ServerAuth').oneOf?.map(propertyKeys)).toEqual(
      expect.arrayContaining([
        keys(SERVER_AUTH_OAUTH),
        keys(SERVER_AUTH_API_KEY),
      ])
    );
  });

  it('Connector target, for an app and for a server', () => {
    const variants = (schema('Connector').properties?.target ?? {}) as Schema;
    const targets = (
      variants.oneOf ??
      schema('ConnectorTarget').oneOf ??
      []
    ).map(propertyKeys);
    expect(targets).toEqual(
      expect.arrayContaining([keys(APP_CONNECTOR.target), keys(SERVER_TARGET)])
    );
  });

  it('ConnectStep, every step', () => {
    expect(schema('ConnectStep').oneOf?.map(propertyKeys)).toEqual(
      expect.arrayContaining([
        keys(OPEN_URL),
        keys(EMBEDDED_DIALOG),
        keys(NANGO_CONNECT),
      ])
    );
  });

  it('notices, and the kinds each carries', () => {
    expect(propertyKeys(schema('ConnectorNotice'))).toEqual(
      keys(APP_CONNECTOR.notices[0])
    );
    expect(propertyKeys(schema('CatalogNotice'))).toEqual(
      keys(CATALOG_PAGE.apps[0].notices[0])
    );
    expect(schema('ConnectorNoticeKind').enum?.sort()).toEqual(
      ['mustReconnect', 'outage', 'upgradeAvailable'].sort()
    );
    expect(MUST_RECONNECT.kind).toBe('mustReconnect');
    expect(schema('CatalogNoticeKind').enum?.sort()).toEqual([
      'outage',
      'unavailable',
    ]);
    expect(schema('CatalogAvailability').enum?.sort()).toEqual([
      'available',
      UNAVAILABLE_APP.availability,
    ]);
  });

  it('CatalogPage and CatalogApp', () => {
    expect(propertyKeys(schema('CatalogPage'))).toEqual(keys(CATALOG_PAGE));
    expect(propertyKeys(schema('CatalogApp'))).toEqual(
      keys(CATALOG_PAGE.apps[0])
    );
  });
});
