import type {
  DiagnosticEvent,
  Event,
  EventSnapshot,
} from '@app/observability/generated/native-diagnostics';
import { describe, expect, it } from 'vitest';
import { killedWhileOpening, withoutFrontPane } from './termination-recovery';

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

describe('killedWhileOpening', () => {
  it('blames a pane opened shortly before an in-front kill', () => {
    expect(
      killedWhileOpening(
        snapshot([
          [0, started],
          [3_000, navigated('channel')],
          [4_000, navigated('pdf')],
          [25_000, killed],
        ])
      )
    ).toEqual({ route: 'pdf', msBeforeKill: 21_000 });
  });

  it('blames the URL a reloaded document died loading', () => {
    expect(
      killedWhileOpening(
        snapshot([
          [0, killed, OLDER],
          [1_000, started],
          [3_400, killed],
        ])
      )
    ).toEqual({ route: null, msBeforeKill: 2_400 });
  });

  it('leaves a kill in the background alone', () => {
    expect(
      killedWhileOpening(
        snapshot([
          [0, navigated('pdf')],
          [1_000, { kind: 'background' }],
          [5_000, killed],
        ])
      )
    ).toBeUndefined();
    expect(
      killedWhileOpening(
        snapshot([
          [0, navigated('pdf')],
          [1_000, { kind: 'visibility', visible: false }],
          [5_000, killed],
        ])
      )
    ).toBeUndefined();
  });

  it('counts the app coming back to the front', () => {
    expect(
      killedWhileOpening(
        snapshot([
          [0, { kind: 'background' }],
          [1_000, { kind: 'foreground' }],
          [2_000, navigated('pdf')],
          [5_000, killed],
        ])
      )
    ).toEqual({ route: 'pdf', msBeforeKill: 3_000 });
  });

  it('leaves a kill long after the last opening alone', () => {
    expect(
      killedWhileOpening(
        snapshot([
          [0, navigated('pdf')],
          [61_000, killed],
        ])
      )
    ).toBeUndefined();
  });

  it('needs a kill of the document this one replaces', () => {
    expect(
      killedWhileOpening(snapshot([[0, navigated('pdf')]]))
    ).toBeUndefined();
    expect(
      killedWhileOpening(
        snapshot([
          [0, navigated('pdf'), OLDER],
          [5_000, killed, OLDER],
          [6_000, started],
        ])
      )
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
  });

  it('keeps the only pane', () => {
    expect(withoutFrontPane('/pdf/p1')).toBeUndefined();
    expect(withoutFrontPane('/')).toBeUndefined();
  });
});
