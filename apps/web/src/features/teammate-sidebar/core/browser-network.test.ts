import type { BrowserNetworkEvent } from '@service-agent-harness/generated/schemas';
import { describe, expect, it } from 'vitest';
import { browserNetworkState } from './browser-network';

function event(fields: Partial<BrowserNetworkEvent>): BrowserNetworkEvent {
  return {
    at: '2026-12-03T10:00:00Z',
    id: '0193a000-0000-7000-8000-000000000000',
    kind: 'leased',
    ...fields,
  };
}

describe('teammate browser network', () => {
  it('is unknown before the first change', () => {
    expect(browserNetworkState([])).toBeUndefined();
  });

  it('is residential in the latest lease or move’s country', () => {
    expect(
      browserNetworkState([
        event({ kind: 'resumed', country: null }),
        event({ kind: 'direct', reason: 'probe_failed' }),
        event({ kind: 'moved', country: 'GB', reason: 'country' }),
        event({ kind: 'leased', country: 'US' }),
      ])
    ).toEqual({ kind: 'residential', country: 'GB' });
    expect(browserNetworkState([event({ kind: 'resumed' })])).toEqual({
      kind: 'residential',
      country: null,
    });
  });

  it('is direct after a fallback, with why', () => {
    expect(
      browserNetworkState([
        event({ kind: 'direct', reason: 'none_free' }),
        event({ kind: 'leased', country: 'US' }),
      ])
    ).toEqual({ kind: 'direct', reason: 'noResidentialIp' });
    expect(
      browserNetworkState([event({ kind: 'direct', reason: 'unreachable' })])
    ).toEqual({ kind: 'direct', reason: 'unreachable' });
  });

  it('is direct once its lease is released', () => {
    expect(
      browserNetworkState([
        event({ kind: 'released', reason: 'stale' }),
        event({ kind: 'leased', country: 'US' }),
      ])
    ).toEqual({ kind: 'direct', reason: null });
  });
});
