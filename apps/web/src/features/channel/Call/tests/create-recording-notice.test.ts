import { describe, expect, it } from 'vitest';
import { recordingNotice } from '../primitives/create-recording-notice';

describe('recordingNotice', () => {
  it('says a delete happened, from recording or from stopped', () => {
    expect(recordingNotice('discarded', 'recording')).toBe('deleted');
    expect(recordingNotice('discarded', 'stopped')).toBe('deleted');
  });

  it('says nothing to someone who joins after a delete', () => {
    expect(recordingNotice('discarded', undefined)).toBe(undefined);
    expect(recordingNotice('discarded', 'off')).toBe(undefined);
  });

  it('tells a start after a delete from a resume after a stop', () => {
    expect(recordingNotice('recording', 'discarded')).toBe('started');
    expect(recordingNotice('recording', 'stopped')).toBe('resumed');
  });

  it('says nothing for a plain stop or no change', () => {
    expect(recordingNotice('stopped', 'recording')).toBe(undefined);
    expect(recordingNotice('recording', 'recording')).toBe(undefined);
  });
});
