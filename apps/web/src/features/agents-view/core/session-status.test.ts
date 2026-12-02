import { describe, expect, it } from 'vitest';
import { sessionRowStatus } from './session-status';

describe('sessionRowStatus', () => {
  it('marks a row under Waiting on you as unread, since its heading says it waits', () => {
    expect(sessionRowStatus('waiting', false, false, true)).toBe('unread');
  });

  it('shows the waiting glyph on a waiting row anywhere else', () => {
    expect(sessionRowStatus('waiting', false, false, false)).toBe('waiting');
    expect(sessionRowStatus('waiting', false, true, false)).toBe('waiting');
  });

  it('shows work in progress before a past failure or unread state', () => {
    expect(sessionRowStatus('starting', false, false, false)).toBe('working');
    expect(sessionRowStatus('working', true, true, false)).toBe('working');
  });

  it('reads a dormant session as failed, unread or idle', () => {
    expect(sessionRowStatus('dormant', true, true, false)).toBe('failed');
    expect(sessionRowStatus('dormant', false, true, false)).toBe('unread');
    expect(sessionRowStatus('dormant', false, false, false)).toBe('idle');
  });
});
