import {
  encodePanes,
  formatPanePath,
} from '@app/lib/split-router/routes/codec';
import {
  canonicalRoute,
  createRoutesManifest,
} from '@app/lib/split-router/routes/manifest';
import type { PaneId } from '@app/lib/split-router/routes/types';
import { appRoutes } from '@app/lib/split-router/tests/fixtures';
import type {
  DiagnosticEvent,
  Event,
  EventSnapshot,
} from '@app/observability/generated/native-diagnostics';
import { describe, expect, it } from 'vitest';
import {
  frontPanePath,
  killedWhileOpening,
  nextOpenedPanes,
  type OpenedPanes,
  withoutFrontPane,
} from './termination-recovery';

const PREVIOUS = '0193f0aa-0000-7000-8000-000000000001';
const OLDER = '0193f0aa-0000-7000-8000-000000000002';

function snapshot(
  events: [at: number, event: Event, frontend?: string][]
): EventSnapshot {
  return {
    events: events.map(
      ([timestampMs, event, frontend = PREVIOUS], index): DiagnosticEvent => ({
        sequence: index + 1,
        timestampMs,
        frontendInstanceId: frontend,
        event,
      })
    ),
    currentFrontendInstanceId: PREVIOUS,
    heartbeat: null,
    dropped: 0,
    memoryWarningReporting: true,
  };
}

const navigated = (route: string): Event => ({
  kind: 'navigated',
  cause: 'navigate',
  route,
  from_route: null,
  entity_type: null,
});
const started: Event = { kind: 'started', previous_instance_id: null };
const killed: Event = { kind: 'web_content_terminated' };

/** Read a second after the kill, as the reload that follows it does. */
const afterKill = (events: [at: number, event: Event, frontend?: string][]) =>
  killedWhileOpening(snapshot(events), (events.at(-1)?.[0] ?? 0) + 1_000);

describe('killedWhileOpening', () => {
  it('blames a pane opened shortly before an in-front kill', () => {
    expect(
      afterKill([
        [0, started],
        [3_000, navigated('channel')],
        [4_000, navigated('pdf')],
        [25_000, killed],
      ])
    ).toEqual({ route: 'pdf', msBeforeKill: 21_000 });
  });

  it('blames the URL a reloaded document died loading', () => {
    expect(
      afterKill([
        [0, killed, OLDER],
        [1_000, started],
        [3_400, killed],
      ])
    ).toEqual({ route: null, msBeforeKill: 2_400 });
  });

  it('leaves a kill after the app left the front alone', () => {
    expect(
      afterKill([
        [0, navigated('pdf')],
        [1_000, { kind: 'background' }],
        [5_000, killed],
      ])
    ).toBeUndefined();
    expect(
      afterKill([
        [0, navigated('pdf')],
        [1_000, { kind: 'visibility', visible: false }],
        [5_000, killed],
      ])
    ).toBeUndefined();
    // iOS tells the app of a kill while it was away only once it returns.
    expect(
      afterKill([
        [0, navigated('pdf')],
        [1_000, { kind: 'background' }],
        [20_000, { kind: 'foreground' }],
        [20_100, killed],
      ])
    ).toBeUndefined();
  });

  it('leaves a document that started in the background alone', () => {
    expect(
      afterKill([
        [0, { kind: 'background' }, OLDER],
        [1_000, killed, OLDER],
        [2_000, started],
        [6_000, killed],
      ])
    ).toBeUndefined();
  });

  it('counts an opening after the app came back to the front', () => {
    expect(
      afterKill([
        [0, { kind: 'background' }],
        [1_000, { kind: 'foreground' }],
        [2_000, navigated('pdf')],
        [5_000, killed],
      ])
    ).toEqual({ route: 'pdf', msBeforeKill: 3_000 });
  });

  it('takes no search write for an opening', () => {
    const search: Event = {
      kind: 'navigated',
      cause: 'search',
      route: 'channel',
      from_route: 'channel',
      entity_type: null,
    };
    expect(
      afterKill([
        [0, navigated('pdf')],
        [70_000, search],
        [75_000, killed],
      ])
    ).toBeUndefined();
    expect(
      afterKill([
        [0, navigated('pdf')],
        [1_000, { kind: 'background' }],
        [5_000, { kind: 'foreground' }],
        [6_000, search],
        [8_000, killed],
      ])
    ).toBeUndefined();
  });

  it('leaves a kill long after the last opening alone', () => {
    expect(
      afterKill([
        [0, navigated('pdf')],
        [61_000, killed],
      ])
    ).toBeUndefined();
  });

  it('leaves a kill long before this document started alone', () => {
    const events = snapshot([
      [0, navigated('pdf')],
      [5_000, killed],
    ]);
    expect(killedWhileOpening(events, 6_000)).toBeDefined();
    expect(killedWhileOpening(events, 3_600_000)).toBeUndefined();
  });

  it('needs a kill of the document this one replaces', () => {
    expect(afterKill([[0, navigated('pdf')]])).toBeUndefined();
    expect(
      afterKill([
        [0, navigated('pdf'), OLDER],
        [5_000, killed, OLDER],
        [6_000, started],
      ])
    ).toBeUndefined();
  });
});

describe('withoutFrontPane', () => {
  it('drops the front pane and its search', () => {
    expect(
      withoutFrontPane(
        '/home/~/channel/c1/~/pdf/p1?s1.channel.message=m1&s2.pdf.page=3&layout=r3ppp&channel_message_id=m1'
      )
    ).toBe('/home/~/channel/c1?s1.channel.message=m1&channel_message_id=m1');
  });

  it('keeps encoded segments as they were', () => {
    expect(withoutFrontPane('/drive/a%7Eb/~/pdf/p1')).toBe('/drive/a%7Eb');
    expect(frontPanePath('/drive/a%7Eb/~/pdf/p1?s1.pdf.page=2')).toBe(
      '/pdf/p1'
    );
  });

  it('leaves the default view in place of the only pane', () => {
    expect(withoutFrontPane('/pdf/p1?s0.pdf.page=3')).toBe('/');
    expect(frontPanePath('/')).toBeUndefined();
  });
});

describe('nextOpenedPanes', () => {
  const record = (paths: string[], frontend = PREVIOUS): OpenedPanes => ({
    frontend,
    paths,
  });

  it('keeps every pane a document restores at start', () => {
    const first = nextOpenedPanes(
      record(['/pdf/old'], OLDER),
      PREVIOUS,
      '/home',
      'initial'
    );
    expect(first).toEqual(record(['/home']));
    expect(nextOpenedPanes(first, PREVIOUS, '/pdf/p1', 'initial')).toEqual(
      record(['/home', '/pdf/p1'])
    );
  });

  it('keeps only the pane the app opened last', () => {
    expect(
      nextOpenedPanes(record(['/home']), PREVIOUS, '/pdf/p1', 'navigate')
    ).toEqual(record(['/pdf/p1']));
  });

  it('keeps the opening through a search write', () => {
    expect(
      nextOpenedPanes(record(['/pdf/p1']), PREVIOUS, '/channel/c1', 'search')
    ).toBeUndefined();
  });

  it('forgets every opening on a step back or forward', () => {
    for (const cause of ['history', 'external'] as const) {
      expect(
        nextOpenedPanes(record(['/pdf/p1']), PREVIOUS, '/channel/c1', cause)
      ).toEqual(record([]));
    }
  });

  it('names a pane as the URL the router writes does', () => {
    const routes = createRoutesManifest(appRoutes);
    const pane = (type: string, id: string) =>
      canonicalRoute(routes, {
        matches: [
          { id: 'app', params: {} },
          { id: 'block', params: { type, id } },
        ],
      })!;
    const front = pane('pdf', 'a ~b');
    const url = encodePanes(
      routes,
      [
        {
          paneId: 'p1' as PaneId,
          entry: { id: 'e1', location: { route: pane('channel', 'c1') } },
        },
        {
          paneId: 'p2' as PaneId,
          entry: { id: 'e2', location: { route: front } },
        },
      ],
      { path: '/', search: '', hash: '' }
    );
    expect(frontPanePath(`${url.path}${url.search}`)).toBe(
      formatPanePath(routes, front)
    );
  });
});
