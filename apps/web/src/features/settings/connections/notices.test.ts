import type { CatalogApp, Connector } from '@queries/connectors';
import { describe, expect, it } from 'vitest';
import {
  catalogNotices,
  catalogStatusLabel,
  connectionNotices,
  mustReconnect,
  noticeText,
  reconnectAsked,
} from './notices';

// The sources' names; "Connect" only as a word of its own, capitalized.
const SOURCE_NAMES = /\bConnect\b|[Nn]ango|[Cc]omposio|[Pp]ipedream/;

function catalogApp(overrides: Partial<CatalogApp> = {}): CatalogApp {
  return {
    key: 'app/linear',
    slug: 'linear',
    name: 'Linear',
    categories: [],
    products: [],
    availability: 'available',
    source: 'macro',
    ...overrides,
  };
}

describe('notice text', () => {
  it.each([
    ['outage', 'Linear is having problems right now. Calls may fail.'],
    [
      'upgradeAvailable',
      'A new Linear connection is available. Reconnect to keep everything working.',
    ],
    ['mustReconnect', 'Reconnect Linear to keep using it.'],
    ['unavailable', 'Linear can’t be connected right now.'],
  ] as const)('defaults %s to words that never name a source', (kind, text) => {
    expect(noticeText({ kind }, 'Linear')).toBe(text);
    expect(noticeText({ kind }, 'Linear')).not.toMatch(SOURCE_NAMES);
  });

  it('says the catalog’s own text when it has some', () => {
    expect(
      noticeText({ kind: 'outage', message: 'Back by noon.' }, 'Linear')
    ).toBe('Back by noon.');
    expect(noticeText({ kind: 'outage', message: '  ' }, 'Linear')).toBe(
      'Linear is having problems right now. Calls may fail.'
    );
  });
});

describe('connection notices', () => {
  const connector = (notices?: Connector['notices']): Connector => ({
    key: 'app/linear',
    target: { type: 'app', slug: 'linear' },
    name: 'Linear',
    status: 'connected',
    connectable: true,
    mcp: true,
    api: false,
    importAvailable: false,
    source: 'macro',
    notices,
  });

  it('reads none when the server sent none', () => {
    expect(connectionNotices(connector())).toEqual([]);
  });

  it('asks to reconnect for a nudge or a must, never for an outage', () => {
    const outage = connectionNotices(connector([{ kind: 'outage' }]));
    const nudge = connectionNotices(connector([{ kind: 'upgradeAvailable' }]));
    const must = connectionNotices(
      connector([{ kind: 'mustReconnect', message: null }])
    );
    expect(must).toEqual([{ kind: 'mustReconnect', message: undefined }]);
    expect([outage, nudge, must].map(reconnectAsked)).toEqual([
      false,
      true,
      true,
    ]);
    expect([outage, nudge, must].map(mustReconnect)).toEqual([
      false,
      false,
      true,
    ]);
  });
});

describe('catalog notices', () => {
  it('shows the server’s notices, an outage on a connectable app included', () => {
    expect(
      catalogNotices(
        catalogApp({ notices: [{ kind: 'outage', message: 'Slow' }] })
      )
    ).toEqual([{ kind: 'outage', message: 'Slow' }]);
  });

  it('says an unavailable app can’t be connected even without a notice', () => {
    expect(catalogNotices(catalogApp({ availability: 'unavailable' }))).toEqual(
      [{ kind: 'unavailable' }]
    );
    expect(catalogNotices(catalogApp())).toEqual([]);
  });

  // The team-agent rows and the agent/routine app picker show this word
  // instead of Connect, and can't pick an app that has one.
  it('labels only apps that can’t be connected, an outage as temporary', () => {
    expect(catalogStatusLabel(catalogApp())).toBeUndefined();
    expect(
      catalogStatusLabel(catalogApp({ notices: [{ kind: 'outage' }] }))
    ).toBeUndefined();
    expect(
      catalogStatusLabel(
        catalogApp({
          availability: 'unavailable',
          notices: [{ kind: 'outage' }],
        })
      )
    ).toBe('Temporarily unavailable');
    expect(
      catalogStatusLabel(
        catalogApp({
          availability: 'unavailable',
          notices: [{ kind: 'unavailable' }],
        })
      )
    ).toBe('Unavailable');
    expect(
      catalogStatusLabel(catalogApp({ availability: 'unavailable' }))
    ).toBe('Unavailable');
  });
});
