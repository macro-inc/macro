import { ThrownResultError } from '@core/util/result';
import { describe, expect, it } from 'vitest';
import { addRefusal } from './team-agent-add';

describe('addRefusal', () => {
  const refused = (code: string) =>
    addRefusal(new ThrownResultError([{ code, message: code }]));

  it('reads a declined card and a full size as their own states', () => {
    expect(refused('PAYMENT_DECLINED')).toEqual({ kind: 'declined' });
    expect(refused('NO_ROOM')).toEqual({ kind: 'no_room' });
  });

  it('names the other refusals, and anything else as unknown', () => {
    expect(refused('INVITE_IN_PROGRESS')).toEqual({
      kind: 'refused',
      reason: 'in_progress',
    });
    expect(refused('PURCHASE_CONFIRMING')).toEqual({
      kind: 'refused',
      reason: 'confirming',
    });
    expect(refused('HAS_COMPUTER')).toEqual({
      kind: 'refused',
      reason: 'has_computer',
    });
    expect(refused('SOMETHING_NEW')).toEqual({
      kind: 'refused',
      reason: 'unknown',
    });
    expect(addRefusal(new Error('network'))).toEqual({
      kind: 'refused',
      reason: 'unknown',
    });
  });
});
