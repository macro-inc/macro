import { describe, expect, it } from 'vitest';
import { hostStatusText, pickedHost } from './teammate-host';

const host = (
  harnessId: string,
  ok: boolean,
  reason: string | null = null,
  resource: string | null = null
) =>
  ({
    harnessId,
    eligibility: { ok, reason, resource },
  }) as Parameters<typeof hostStatusText>[0] & { harnessId: string };

describe('hostStatusText', () => {
  it('says a machine that can run an agent is ready', () => {
    expect(hostStatusText(host('a', true))).toBe('Ready');
  });

  it('says why one cannot, naming the short resource', () => {
    expect(hostStatusText(host('a', false, 'offline'))).toBe('Offline');
    expect(hostStatusText(host('a', false, 'noEngine'))).toBe(
      'Needs Docker or Podman'
    );
    expect(hostStatusText(host('a', false, 'belowFloor', 'disk'))).toBe(
      'Needs more free disk'
    );
  });

  it('reads a reason a newer server sends as not able to run it', () => {
    expect(hostStatusText(host('a', false, 'somethingNew'))).toBe(
      "That computer can't run an agent teammate right now."
    );
  });
});

describe('pickedHost', () => {
  const hosts = [
    host('off', false, 'offline'),
    host('a', true),
    host('b', true),
  ];

  it('keeps the chosen machine while it can run the agent', () => {
    expect(pickedHost(hosts, 'b')).toBe('b');
  });

  it('falls back to the first machine that can', () => {
    expect(pickedHost(hosts, undefined)).toBe('a');
    expect(pickedHost(hosts, 'off')).toBe('a');
  });

  it('picks nothing when none can', () => {
    expect(pickedHost([host('off', false, 'offline')], undefined)).toBe(
      undefined
    );
  });
});
