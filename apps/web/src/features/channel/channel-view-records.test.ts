import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createChannelViewRecords } from './channel-view-records';

function setup(initial: { ready: boolean; shown: boolean }) {
  const [ready, setReady] = createSignal(initial.ready);
  const [shown, setShown] = createSignal(initial.shown);
  const records: string[] = [];
  const dispose = createRoot((dispose) => {
    createChannelViewRecords({
      ready,
      shown,
      record: () => records.push('view'),
      onLeave: () => records.push('leave'),
      onReturn: () => records.push('return'),
    });
    return dispose;
  });
  return { setReady, setShown, records, dispose };
}

describe('createChannelViewRecords', () => {
  it('records on entry and on leaving an open channel', () => {
    const channel = setup({ ready: false, shown: true });
    expect(channel.records).toEqual([]);
    channel.setReady(true);
    expect(channel.records).toEqual(['view']);
    channel.dispose();
    expect(channel.records).toEqual(['view', 'view']);
  });

  it('records when its tab parks, and on return starts a new visit and records again', () => {
    const channel = setup({ ready: true, shown: true });
    channel.setShown(false);
    expect(channel.records).toEqual(['view', 'leave', 'view']);
    channel.setShown(true);
    expect(channel.records).toEqual([
      'view',
      'leave',
      'view',
      'return',
      'view',
    ]);
  });

  it('records nothing when a parked channel unmounts (its tab is closed or discarded)', () => {
    const channel = setup({ ready: true, shown: true });
    channel.setShown(false);
    const atPark = [...channel.records];
    channel.dispose();
    expect(channel.records).toEqual(atPark);
  });

  it('waits for its tab to show before the entry view when it loads parked', () => {
    const channel = setup({ ready: true, shown: false });
    expect(channel.records).toEqual([]);
    channel.setShown(true);
    expect(channel.records).toEqual(['view']);
  });
});
