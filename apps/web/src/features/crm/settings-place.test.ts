import type { EntryState } from '@components/app/split-layout/layoutManager';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createEntryPlace } from './settings-place';

/** One split history entry, its captors, and the layout's capture. */
function fakeEntry() {
  const state: EntryState = {};
  const captors = new Map<string, () => unknown>();
  let captures = 0;
  const capture = () => {
    for (const [key, getter] of captors) state[key] = getter();
  };
  return {
    state,
    captures: () => captures,
    /** What the layout does just before it navigates away from the entry. */
    navigateAway: capture,
    handle: {
      currentEntryState: () => ({ ...state }),
      registerEntryStateCaptor: (key: string, getter: () => unknown) => {
        captors.set(key, getter);
        return () => {
          if (captors.get(key) === getter) captors.delete(key);
        };
      },
      captureEntryState: () => {
        captures += 1;
        capture();
      },
    },
  };
}

describe('createEntryPlace', () => {
  it('resumes what the last mount kept, writing it once as that mount goes', () => {
    const entry = fakeEntry();
    const [left] = createSignal(false);
    createRoot((dispose) => {
      const page = createEntryPlace(entry.handle, left).slot<string>('page');
      expect(page.restored).toBeUndefined();
      page.keep('editor');
      page.keep('format');
      expect(entry.captures()).toBe(0);
      dispose();
    });
    expect(entry.captures()).toBe(1);

    createRoot((dispose) => {
      const page = createEntryPlace(entry.handle, left).slot<string>('page');
      expect(page.restored).toBe('format');
      dispose();
    });
    expect(entry.captures()).toBe(1);
  });

  it('forgets the place when CRM is left for another settings tab', () => {
    const entry = fakeEntry();
    const [left, setLeft] = createSignal(false);
    createRoot((dispose) => {
      const page = createEntryPlace(entry.handle, left).slot<string>('page');
      page.keep('editor');
      entry.navigateAway();
      setLeft(true);
      dispose();
    });
    expect(entry.state.page).toBeUndefined();

    setLeft(false);
    createRoot((dispose) => {
      const page = createEntryPlace(entry.handle, left).slot<string>('page');
      expect(page.restored).toBeUndefined();
      dispose();
    });
  });

  it('gives a slot asked for again in the same mount its latest value', () => {
    const entry = fakeEntry();
    const [left] = createSignal(false);
    createRoot((dispose) => {
      const place = createEntryPlace(entry.handle, left);
      place.slot<string>('edit').keep('draft');
      expect(place.slot<string>('edit').restored).toBe('draft');
      dispose();
    });
  });
});
