import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { onCleanup, untrack } from 'solid-js';
import type { KeptValue, SettingsPlace } from './context/settings-place';

type EntryHandle = Pick<
  SplitHandle,
  'currentEntryState' | 'registerEntryStateCaptor' | 'captureEntryState'
>;

/**
 * Keeps CRM settings' place in their split entry's in-memory state. The layout
 * reads it just before navigating away, so Back resumes it; settings that go
 * away in place (the route remounting its view) write it as they go, so the
 * next mount resumes it. Leaving CRM for another settings tab can rewrite this
 * same entry, so it forgets the place and a later visit starts over.
 */
export function createEntryPlace(
  handle: EntryHandle,
  leftCrm: () => boolean
): SettingsPlace {
  const kept = new Map<string, unknown>();
  const teardowns: (() => void)[] = [];
  let unwritten = false;
  onCleanup(() => {
    if (untrack(leftCrm)) {
      for (const key of kept.keys()) kept.set(key, undefined);
      unwritten = true;
    }
    if (unwritten) handle.captureEntryState();
    for (const teardown of teardowns) teardown();
  });
  return {
    slot<T>(key: string): KeptValue<T> {
      if (!kept.has(key)) {
        kept.set(
          key,
          untrack(() => handle.currentEntryState()?.[key])
        );
        teardowns.push(
          handle.registerEntryStateCaptor(key, () => {
            unwritten = false;
            return kept.get(key);
          })
        );
      }
      return {
        restored: kept.get(key) as T | undefined,
        keep: (value) => {
          kept.set(key, value);
          unwritten = true;
        },
      };
    },
  };
}
