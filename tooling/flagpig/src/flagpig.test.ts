import { afterEach, beforeEach, describe, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { EXIT, options, parse, run } from './cli';
import type { Declarations } from './declared';
import {
  parseSdkExperimentalFromSource,
  readSdkExperimental,
} from '../../../packages/sdk/scripts/experimental-flags';
import { createHandler } from './server';
import { readLocal, Store, startupFlags } from './store';

let dir: string;
let statePath: string;

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'flagpig-'));
  statePath = join(dir, 'flagpig.json');
});
afterEach(() => rmSync(dir, { recursive: true, force: true }));

const declared: Declarations = {
  'connect-v2': { description: 'C.', local: false },
  'enable-a': { description: 'A.', local: true, dev: true },
  'enable-b': { description: 'B.', local: false },
};

describe('declared flags', () => {
  test('serve their local values; a local edit wins and survives a reload', () => {
    const store = new Store(statePath, declared);
    expect(store.flags()).toEqual({
      'connect-v2': { enabled: false, source: 'declared' },
      'enable-a': { enabled: true, source: 'declared' },
      'enable-b': { enabled: false, source: 'declared' },
    });
    store.set('enable-b', true);
    expect(new Store(statePath, declared).get('enable-b')).toEqual({ enabled: true, source: 'local' });
  });

  test('unset goes back to the declared local value', () => {
    const store = new Store(statePath, declared);
    store.set('enable-a', false);
    expect(store.unset('enable-a')).toEqual({ enabled: true, source: 'declared' });
    expect(readLocal(statePath)).toEqual({});
  });

  test('undeclared keys are refused and an edit of a flag no longer declared is dropped', () => {
    const store = new Store(statePath, declared);
    expect(() => store.set('enable-undeclared', true)).toThrow('not declared in feature-flags.json');
    expect(() => store.unset('enable-undeclared')).toThrow('not declared');
    expect(store.get('enable-undeclared')).toBeUndefined();
    store.set('enable-b', true);
    const fewer = new Store(statePath, { 'enable-a': { description: 'A.', local: true } });
    expect(fewer.flags()).toEqual({ 'enable-a': { enabled: true, source: 'declared' } });
  });

  test('a missing, empty or unparsable state file has no local edits', () => {
    expect(readLocal(statePath)).toEqual({});
    writeFileSync(statePath, '');
    expect(readLocal(statePath)).toEqual({});
    writeFileSync(statePath, '{"flags": {"enable-a": ');
    expect(readLocal(statePath)).toEqual({});
  });
});

describe('startup flags', () => {
  test('FLAGPIG_ON and FLAGPIG_OFF set local values of declared flags', () => {
    const values = startupFlags({ FLAGPIG_ON: 'connect-v2, enable-b,', FLAGPIG_OFF: 'enable-a' });
    expect(values).toEqual({ 'connect-v2': true, 'enable-b': true, 'enable-a': false });
    const store = new Store(statePath, declared);
    store.putLocal(values);
    expect(store.get('connect-v2')).toEqual({ enabled: true, source: 'local' });
  });

  test('a doubled or undeclared key is refused', () => {
    expect(startupFlags({})).toEqual({});
    expect(() => startupFlags({ FLAGPIG_ON: 'nango', FLAGPIG_OFF: 'nango' })).toThrow('both');
    expect(() => new Store(statePath, declared).putLocal({ nango: true })).toThrow('not declared');
  });
});

describe('HTTP API', () => {
  function server() {
    const handle = createHandler({ store: new Store(statePath, declared), dashboard: '<html>flagPig</html>' });
    return async (method: string, path: string, body?: unknown) => {
      const response = await handle(
        new Request(`http://flagpig${path}`, { method, body: body === undefined ? undefined : JSON.stringify(body) })
      );
      const text = await response.text();
      return { status: response.status, body: text.startsWith('<') ? text : JSON.parse(text || 'null'), headers: response.headers };
    };
  }

  test('lists every declared flag, with detail on request', async () => {
    const call = server();
    expect((await call('GET', '/api/flags')).body).toEqual({
      flags: { 'connect-v2': false, 'enable-a': true, 'enable-b': false },
    });
    expect((await call('GET', '/api/flags?detail=1')).body.flags['enable-a']).toEqual({
      enabled: true,
      source: 'declared',
      local: true,
      description: 'A.',
    });
  });

  test('get, set and reset a declared flag; an undeclared one is a 404', async () => {
    const call = server();
    expect((await call('GET', '/api/flags/enable-b')).body).toEqual({ key: 'enable-b', enabled: false });
    expect(await call('PUT', '/api/flags/enable-b', { enabled: true })).toMatchObject({
      status: 200,
      body: { key: 'enable-b', enabled: true, source: 'local' },
    });
    expect((await call('PUT', '/api/flags/enable-b', { enabled: 'yes' })).status).toBe(400);
    expect(await call('POST', '/api/flags/enable-b/reset')).toMatchObject({
      body: { key: 'enable-b', enabled: false, source: 'declared' },
    });
    for (const [method, path] of [
      ['GET', '/api/flags/enable-x'],
      ['PUT', '/api/flags/enable-x'],
      ['POST', '/api/flags/enable-x/reset'],
      ['DELETE', '/api/flags/enable-b'],
      ['GET', '/api/settings'],
    ]) {
      expect((await call(method, path, method === 'PUT' ? { enabled: true } : undefined)).status, `${method} ${path}`).toBe(404);
    }
    expect((await call('GET', '/api/flags/%E0%A4%A')).status).toBe(400);
  });

  test('status counts flags by source; there is no sync or drift route', async () => {
    const call = server();
    await call('PUT', '/api/flags/enable-b', { enabled: true });
    expect((await call('GET', '/api/status')).body).toEqual({ ok: true, flags: 3, on: 2, bySource: { declared: 2, local: 1 } });
    expect((await call('POST', '/api/sync')).status).toBe(404);
    expect((await call('GET', '/api/drift')).status).toBe(404);
  });

  test('CORS, health and the dashboard', async () => {
    const call = server();
    const preflight = await call('OPTIONS', '/api/flags/x');
    expect(preflight.status).toBe(204);
    expect(preflight.headers.get('Access-Control-Allow-Origin')).toBe('*');
    expect((await call('GET', '/api/flags')).headers.get('Access-Control-Allow-Origin')).toBe('*');
    expect((await call('GET', '/healthz')).body).toEqual({ ok: true });
    expect((await call('GET', '/')).body).toContain('flagPig');
  });
});

describe('CLI', () => {
  test('the CLI takes on/off in any case and refuses anything else as usage (exit 2)', () => {
    expect(parse(['set', 'a', 'ON'])).toEqual({ kind: 'set', key: 'a', enabled: true });
    expect(parse(['unset', 'a'])).toEqual({ kind: 'unset', key: 'a' });
    expect(parse(['status'])).toEqual({ kind: 'status' });
    for (const bad of [['set', 'a', 'true'], ['set', 'a'], ['add', 'a', 'on'], ['sync'], ['drift'], [], ['get']]) {
      expect(() => parse(bad)).toThrow(expect.objectContaining({ code: EXIT.usage }));
    }
  });

  test('CLI options come out of the arguments wherever they are', () => {
    expect(options(['list', '--json', '--url', 'http://x:1/', '--dashboard', 'https://d/flagpig/'])).toEqual({
      json: true,
      base: 'http://x:1/',
      dashboard: 'https://d/flagpig/',
      rest: ['list'],
    });
  });

  test('CLI exit codes: unreachable is 3, an undeclared flag 1', async () => {
    await expect(run('http://127.0.0.1:9/', '', { kind: 'status' })).rejects.toMatchObject({ code: EXIT.unreachable });
    const server = Bun.serve({ port: 0, fetch: createHandler({ store: new Store(statePath, declared), dashboard: '' }) });
    try {
      const base = `http://localhost:${server.port}/`;
      await expect(run(base, '', { kind: 'get', key: 'nope' })).rejects.toMatchObject({ code: EXIT.refused });
      await expect(run(base, '', { kind: 'set', key: 'nope', enabled: true })).rejects.toMatchObject({ code: EXIT.refused });
      await run(base, '', { kind: 'set', key: 'enable-b', enabled: true });
      expect((await run(base, '', { kind: 'get', key: 'enable-b' })).json).toMatchObject({ key: 'enable-b', enabled: true, source: 'local' });
    } finally {
      server.stop(true);
    }
  });
});

describe('SDK @experimental integration', () => {
  test('extracts @experimental symbols from SDK sources and ignores tests and non-tags', () => {
    const sdkSrc = join(dir, 'sdk-src');
    mkdirSync(join(sdkSrc, 'entities/example'), { recursive: true });
    writeFileSync(
      join(sdkSrc, 'entities/example/namespace.ts'),
      `export class ExampleNamespace {
        /**
         * First method.
         * @experimental enable-a
         */
        async first() {}

        /**
         * Two flags.
         * @experimental enable-a
         * @experimental enable-b
         */
        async both() {}
      }
      // @experimental enable-a
      export const str = "/** @experimental enable-b */";`
    );
    writeFileSync(
      join(sdkSrc, 'entities/example/namespace.test.ts'),
      `/** @experimental enable-b */\nexport const ignored = 1;`
    );

    expect(readSdkExperimental(sdkSrc)).toEqual({
      'enable-a': ['ExampleNamespace.both', 'ExampleNamespace.first'],
      'enable-b': ['ExampleNamespace.both'],
    });
    expect(readSdkExperimental(join(dir, 'missing'))).toEqual({});
    expect(
      parseSdkExperimentalFromSource('/** @experimental */\nexport function f() {}', 'f.ts')
    ).toEqual([]);
    expect(
      parseSdkExperimentalFromSource(
        `export class Closed { a() {} }
        export interface LaterOptions {
          /** @experimental enable-a */
          optionalField?: string;
        }
        /** @experimental enable-b */
        export async function topHelper() {}`,
        'fallback.ts'
      )
    ).toEqual([
      { flag: 'enable-a', symbol: 'LaterOptions.optionalField' },
      { flag: 'enable-b', symbol: 'topHelper' },
    ]);
  });

  test('exposes sdkExperimental only on ?detail=1 and surfaces it in CLI list and get', async () => {
    const sdkExperimental = { 'enable-a': ['ExampleNamespace.first', 'ExampleNamespace.second'] };
    const server = Bun.serve({
      port: 0,
      fetch: createHandler({
        store: new Store(statePath, declared),
        dashboard: '',
        sdkExperimental,
      }),
    });
    try {
      const base = `http://localhost:${server.port}/`;
      const plain = await fetch(`${base}api/flags`).then((r) => r.json());
      expect(plain).toEqual({ flags: { 'connect-v2': false, 'enable-a': true, 'enable-b': false } });

      const detailed = await fetch(`${base}api/flags?detail=1`).then((r) => r.json());
      expect(detailed.flags['enable-a']).toEqual({
        enabled: true,
        source: 'declared',
        local: true,
        description: 'A.',
        sdkExperimental: ['ExampleNamespace.first', 'ExampleNamespace.second'],
      });
      expect(detailed.flags['enable-b']).toEqual({
        enabled: false,
        source: 'declared',
        local: false,
        description: 'B.',
      });

      const listRes = await run(base, '', { kind: 'list' });
      expect(listRes.text).toContain('sdk @experimental (2)');
      const getRes = await run(base, '', { kind: 'get', key: 'enable-a' });
      expect(getRes.text).toContain('sdk @experimental: ExampleNamespace.first, ExampleNamespace.second');
      expect(getRes.json).toMatchObject({
        key: 'enable-a',
        sdkExperimental: ['ExampleNamespace.first', 'ExampleNamespace.second'],
      });
    } finally {
      server.stop(true);
    }
  });
});
