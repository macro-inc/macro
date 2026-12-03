import { describe, expect, it } from 'vitest';
import {
  isRead,
  isViewerOwnRead,
  ownDatabaseSqlRead,
  type RouteContext,
  refusedEntity,
  routeRequest,
  serviceHosts,
} from './routing';

const ARTIFACT = '5b2c8f4e-1f3a-4d6b-9a0e-7c1d2e3f4a5b';
const OWN_DB = '0190f5a0-0000-7000-8000-000000000001';

const context = (overrides: Partial<RouteContext> = {}): RouteContext => ({
  documentId: ARTIFACT,
  level: 'use',
  ownDatabaseId: OWN_DB,
  hosts: {
    storage: 'https://gateway.test/dss',
    email: 'https://gateway.test/email',
    unfurl: 'https://gateway.test/unfurl',
    connection: 'wss://gateway.test/connection-gateway',
  },
  ...overrides,
});

const storage = (path: string) => `https://storage.sdk.invalid${path}`;

describe('routeRequest', () => {
  it('maps an SDK service to its real host and keeps the query', () => {
    expect(
      routeRequest('GET', storage('/documents?limit=5'), context())
    ).toEqual({
      ok: true,
      kind: 'workspace',
      write: false,
      url: 'https://gateway.test/dss/documents?limit=5',
      path: '/documents',
    });
  });

  it('refuses every host that is not an SDK service placeholder', () => {
    for (const url of [
      'https://evil.example/documents',
      'https://gateway.test/dss/documents',
      'http://storage.sdk.invalid/documents',
      'https://storage.sdk.invalid:444/documents',
      'https://user@storage.sdk.invalid/documents',
      'https://nothing.sdk.invalid/documents',
      'not a url',
    ]) {
      expect(routeRequest('GET', url, context())).toEqual({
        ok: false,
        code: 'not_allowed',
      });
    }
  });

  it('refuses unfurl and the websocket gateway, which could carry data out', () => {
    for (const service of ['unfurl', 'connection']) {
      expect(
        routeRequest(
          'POST',
          `https://${service}.sdk.invalid/unfurl/bulk`,
          context()
        )
      ).toEqual({ ok: false, code: 'not_allowed' });
    }
  });

  it("refuses the runtime's own routes, so a page cannot consent or pin for itself", () => {
    for (const path of [
      `/artifacts/${ARTIFACT}/credential`,
      `/artifacts/${ARTIFACT}/consent`,
      `/artifacts/${ARTIFACT}/pin`,
      `/artifacts/${ARTIFACT}/view`,
      `/artifacts/${ARTIFACT}/refresh`,
      `/artifacts/${ARTIFACT}/refresh/feed`,
      `/artifacts/${ARTIFACT}/refresh/feed/approve`,
      '/artifacts/pins',
    ]) {
      expect(routeRequest('POST', storage(path), context())).toEqual({
        ok: false,
        code: 'not_allowed',
      });
    }
  });

  it('holds a Can view page to reads, POST reads and read-only SQL included', () => {
    const view = context({ level: 'view' });
    expect(routeRequest('GET', storage('/documents'), view).ok).toBe(true);
    expect(routeRequest('POST', storage('/items/soup'), view)).toMatchObject({
      ok: true,
      write: false,
    });
    expect(
      routeRequest('POST', storage('/databases/query/read'), view)
    ).toMatchObject({ ok: true, write: false, kind: 'workspace' });
    expect(
      routeRequest('POST', storage('/crm/pipelines/abc/rows'), view)
    ).toMatchObject({ ok: true, write: false });
    expect(routeRequest('PATCH', storage('/documents/x'), view)).toEqual({
      ok: false,
      code: 'read_only',
    });
  });

  it("sends a Can use viewer's own-database writes through the artifact", () => {
    expect(
      routeRequest('POST', storage(`/databases/${OWN_DB}/ops`), context())
    ).toMatchObject({
      ok: true,
      kind: 'own',
      write: true,
      url: `https://gateway.test/dss/artifacts/${ARTIFACT}/database/ops`,
    });
    expect(
      routeRequest(
        'POST',
        storage(`/databases/${OWN_DB}/ops`),
        context({ level: 'edit' })
      )
    ).toMatchObject({
      ok: true,
      kind: 'own',
      url: `https://gateway.test/dss/databases/${OWN_DB}/ops`,
    });
    expect(
      routeRequest('GET', storage(`/databases/${OWN_DB}`), context())
    ).toMatchObject({ ok: true, kind: 'own', write: false });
    expect(
      routeRequest('GET', storage(`/databases/${OWN_DB}0/tables`), context())
    ).toMatchObject({ ok: true, kind: 'workspace' });
  });

  it('serves a visitor shared reads and nothing else', () => {
    const visitor = context({ level: undefined });
    expect(
      routeRequest(
        'GET',
        storage(`/artifacts/${ARTIFACT}/shared/quotas`),
        visitor
      )
    ).toMatchObject({ ok: true, kind: 'shared' });
    expect(routeRequest('GET', storage('/documents'), visitor)).toEqual({
      ok: false,
      code: 'sign_in_required',
    });
    expect(
      routeRequest('GET', storage(`/databases/${OWN_DB}`), visitor)
    ).toEqual({ ok: false, code: 'sign_in_required' });
  });

  it('serves only a stored answer as a shared read, never what lies below it', () => {
    for (const path of [
      `/artifacts/${ARTIFACT}/shared/quotas/preview`,
      `/artifacts/${ARTIFACT}/shared/`,
      `/artifacts/${ARTIFACT}/shared`,
    ]) {
      expect(
        routeRequest('GET', storage(path), context({ level: undefined }))
      ).toEqual({ ok: false, code: 'sign_in_required' });
      expect(
        routeRequest('GET', storage(path), context({ level: 'view' }))
      ).toMatchObject({ ok: true, kind: 'workspace' });
    }
  });
});

describe('isRead', () => {
  it('counts methods and listed POSTs, matching path parameters by segment', () => {
    expect(isRead('get', '/anything')).toBe(true);
    expect(isRead('POST', '/search')).toBe(true);
    expect(isRead('POST', '/crm/pipelines/p1/rows')).toBe(true);
    expect(isRead('POST', '/crm/pipelines/p1/rows/r1')).toBe(false);
    expect(isRead('POST', '/documents')).toBe(false);
    expect(isRead('DELETE', '/items/soup')).toBe(false);
  });
});

describe('isViewerOwnRead', () => {
  it('allows the reads every reader can make, and nothing only the owner sees', () => {
    const own = `/databases/${OWN_DB}`;
    expect(isViewerOwnRead(own, OWN_DB)).toBe(true);
    expect(isViewerOwnRead(`${own}/tables/t1/changes`, OWN_DB)).toBe(true);
    expect(isViewerOwnRead(`${own}/tables/t1/rows/r1/history`, OWN_DB)).toBe(
      true
    );
    expect(isViewerOwnRead(`${own}/views/v1/positions`, OWN_DB)).toBe(true);
    expect(isViewerOwnRead(`${own}/permissions`, OWN_DB)).toBe(false);
    expect(isViewerOwnRead(`${own}/awareness`, OWN_DB)).toBe(false);
    expect(isViewerOwnRead(`${own}x`, OWN_DB)).toBe(false);
    expect(isViewerOwnRead(`${own}/tables/t1/changes/x`, OWN_DB)).toBe(false);
  });
});

describe('ownDatabaseSqlRead', () => {
  const bytesOf = (text: string) => {
    const bytes = new TextEncoder().encode(text);
    const buffer = new ArrayBuffer(bytes.length);
    new Uint8Array(buffer).set(bytes);
    return buffer;
  };
  const encode = (value: unknown) => bytesOf(JSON.stringify(value));
  const decode = (body: ArrayBuffer | undefined) =>
    body && JSON.parse(new TextDecoder().decode(body));

  it('holds a SQL read of the own database to that database alone', () => {
    const body = ownDatabaseSqlRead(
      'POST',
      '/databases/query/read',
      encode({ sql: 'SELECT 1', databaseId: OWN_DB, extra: true }),
      OWN_DB
    );
    expect(decode(body)).toEqual({
      sql: 'SELECT 1',
      databaseId: OWN_DB,
      onlyDatabase: true,
    });
  });

  it('leaves every other request alone', () => {
    const own = encode({ sql: 'SELECT 1', databaseId: OWN_DB });
    for (const [method, path, body] of [
      ['POST', '/databases/query/read', encode({ sql: 'SELECT 1' })],
      [
        'POST',
        '/databases/query/read',
        encode({ sql: 'SELECT 1', databaseId: 'another' }),
      ],
      ['POST', '/databases/query/read', encode({ databaseId: OWN_DB })],
      ['POST', '/databases/query/read', encode([OWN_DB])],
      ['POST', '/databases/query/read', bytesOf('{')],
      ['POST', '/databases/query/read', 'not bytes'],
      ['POST', '/databases/query', own],
      ['GET', '/databases/query/read', own],
    ] as const) {
      expect(ownDatabaseSqlRead(method, path, body, OWN_DB)).toBeUndefined();
    }
  });
});

describe('refusedEntity', () => {
  it('names the item a refused path opens', () => {
    expect(refusedEntity(`/documents/${ARTIFACT}/content`)).toEqual({
      type: 'document',
      id: ARTIFACT,
    });
    expect(refusedEntity(`/databases/${OWN_DB}`)).toEqual({
      type: 'database',
      id: OWN_DB,
    });
    expect(refusedEntity('/documents/preview')).toBeUndefined();
  });
});

describe('serviceHosts', () => {
  it("maps the SDK's services onto the app's hosts, leaving out what it never sends to", () => {
    const hosts = serviceHosts({
      'document-storage-service': 'https://g/dss',
      'auth-service': 'https://g/auth',
      'unfurl-service': 'https://g/unfurl',
      'connection-gateway': 'wss://g/cg',
    });
    expect(hosts).toEqual({
      storage: 'https://g/dss',
      properties: 'https://g/dss',
      search: 'https://g/dss',
      auth: 'https://g/auth',
    });
  });
});
