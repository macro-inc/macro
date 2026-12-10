import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createComposerZoneFollow } from './create-composer-zone-follow';

/** A composer over a device zone, own zone, busy and dirty state the test drives. */
function openComposer() {
  const [device, setDevice] = createSignal<string | undefined>('UTC');
  const [own, setOwn] = createSignal('America/New_York');
  const [busy, setBusy] = createSignal(false);
  const [dirty, setDirty] = createSignal(false);
  let applied = 0;
  const dispose = createRoot((dispose) => {
    createComposerZoneFollow({
      zones: () => [device(), own()],
      busy,
      isDirty: dirty,
      apply: () => applied++,
    });
    return dispose;
  });
  return {
    setDevice,
    setOwn,
    setBusy,
    setDirty,
    applied: () => applied,
    dispose,
  };
}

describe('createComposerZoneFollow', () => {
  it('moves an untouched draft each time the device zone changes', () => {
    const composer = openComposer();
    expect(composer.applied()).toBe(0);
    composer.setDevice('America/Los_Angeles');
    expect(composer.applied()).toBe(1);
    composer.setDevice('Asia/Tokyo');
    expect(composer.applied()).toBe(2);
    composer.dispose();
  });

  it('moves an untouched draft when the person’s own zone changes', () => {
    const composer = openComposer();
    composer.setOwn('America/Los_Angeles');
    expect(composer.applied()).toBe(1);
    composer.dispose();
  });

  it('waits until a busy composer is idle, then moves once', () => {
    const composer = openComposer();
    composer.setBusy(true);
    composer.setDevice('America/Los_Angeles');
    composer.setDevice('Asia/Tokyo');
    expect(composer.applied()).toBe(0);
    composer.setBusy(false);
    expect(composer.applied()).toBe(1);
    composer.setBusy(true);
    composer.setBusy(false);
    expect(composer.applied()).toBe(1);
    composer.dispose();
  });

  it('keeps a changed draft where it is', () => {
    const composer = openComposer();
    composer.setDirty(true);
    composer.setDevice('America/Los_Angeles');
    expect(composer.applied()).toBe(0);
    composer.dispose();
  });
});
