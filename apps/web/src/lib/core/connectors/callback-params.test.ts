import { describe, expect, it, vi } from 'vitest';
import {
  type ConnectorCallback,
  callbackTarget,
  captureConnectorCallback,
  holdForSignIn,
  parseConnectorCallback,
  takeCapturedCallback,
  takeHeldCallback,
} from './callback-params';

const ORIGIN = 'https://app.example.com';
const AGENT = 'macro|agent@example.com';

/** An address bar at `href`, recording what it was replaced with. */
function addressBar(href: string) {
  const bar = {
    location: { href },
    history: {
      state: { kept: true },
      replaceState: vi.fn((_state: unknown, _unused: string, url: string) => {
        bar.location.href = url;
      }),
    },
  };
  return bar;
}

function memoryStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => {
      items.set(key, value);
    },
    removeItem: (key: string) => {
      items.delete(key);
    },
    items,
  };
}

describe('reading a connector callback', () => {
  it.each([
    ['/app/connectors/callback/app/linear', { key: 'app/linear' }],
    [
      '/app/connectors/callback/server/aHR0cHM6Ly94/',
      { key: 'server/aHR0cHM6Ly94' },
    ],
    [
      `/app/connectors/callback/app/linear/${encodeURIComponent(AGENT)}`,
      { key: 'app/linear', account: AGENT },
    ],
  ])('names the connector of %s', (path, target) => {
    expect(callbackTarget(path)).toEqual(target);
  });

  it.each([
    '/app/connectors/callback/app',
    '/app/connectors/callback',
    '/app/settings/connections',
    '/app/connectors/callback/app/linear/%E0%A4%A',
  ])('names no connector for %s', (path) => {
    expect(callbackTarget(path)).toBeUndefined();
  });

  it('reads the session and confirm code, or only the session of a failed flow', () => {
    const base = `${ORIGIN}/app/connectors/callback/app/linear`;
    expect(
      parseConnectorCallback(new URL(`${base}?session=s1&confirm=c1`))
    ).toEqual({ key: 'app/linear', session: 's1', confirm: 'c1' });
    expect(parseConnectorCallback(new URL(`${base}?session=s1`))).toEqual({
      key: 'app/linear',
      session: 's1',
    });
    expect(parseConnectorCallback(new URL(`${base}?confirm=c1`))).toBe(
      undefined
    );
  });
});

describe('taking the bearer values out of the address bar', () => {
  it('replaces the URL without them, keeping the history entry, and holds them once', () => {
    const bar = addressBar(
      `${ORIGIN}/app/connectors/callback/app/linear?session=s1&confirm=c1#top`
    );
    const taken = captureConnectorCallback(bar);
    expect(taken).toEqual({ key: 'app/linear', session: 's1', confirm: 'c1' });
    expect(bar.history.replaceState).toHaveBeenCalledWith(
      { kept: true },
      '',
      `${ORIGIN}/app/connectors/callback/app/linear#top`
    );
    expect(bar.location.href).not.toMatch(/s1|c1/);
    expect(takeCapturedCallback()).toEqual(taken);
    expect(takeCapturedCallback()).toBeUndefined();
  });

  it('leaves other pages and a callback without values alone', () => {
    for (const href of [
      `${ORIGIN}/app/settings/connections?session=s1&confirm=c1`,
      `${ORIGIN}/app/connectors/callback/app/linear`,
    ]) {
      const bar = addressBar(href);
      expect(captureConnectorCallback(bar)).toBeUndefined();
      expect(bar.history.replaceState).not.toHaveBeenCalled();
    }
    expect(takeCapturedCallback()).toBeUndefined();
  });
});

describe('holding a callback across a sign-in', () => {
  const callback: ConnectorCallback = {
    key: 'app/linear',
    account: AGENT,
    session: 's1',
    confirm: 'c1',
  };

  it('gives it back once, for the same connector', () => {
    const storage = memoryStorage();
    expect(holdForSignIn(callback, () => storage)).toBe(true);
    const target = { key: 'app/linear', account: AGENT };
    expect(takeHeldCallback(target, () => storage)).toEqual(callback);
    expect(takeHeldCallback(target, () => storage)).toBeUndefined();
    expect(storage.items.size).toBe(0);
  });

  it('drops one held for another connector or account', () => {
    for (const target of [
      { key: 'app/notion', account: AGENT },
      { key: 'app/linear' },
    ]) {
      const storage = memoryStorage();
      holdForSignIn(callback, () => storage);
      expect(takeHeldCallback(target, () => storage)).toBeUndefined();
      expect(storage.items.size).toBe(0);
    }
  });

  it('ignores a held value that is not a callback', () => {
    const storage = memoryStorage();
    storage.setItem('macro:connector-callback', '{"key":"app/linear"}');
    expect(
      takeHeldCallback({ key: 'app/linear' }, () => storage)
    ).toBeUndefined();
    storage.setItem('macro:connector-callback', 'not json');
    expect(
      takeHeldCallback({ key: 'app/linear' }, () => storage)
    ).toBeUndefined();
  });

  it('reports that it cannot hold one without storage', () => {
    expect(holdForSignIn(callback, () => undefined)).toBe(false);
  });
});
