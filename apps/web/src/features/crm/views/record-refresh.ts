import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, on } from 'solid-js';
import type { CrmQuery } from '../context/crm-sources';

function splitShown() {
  const panel = useSplitPanel();
  return () => panel?.isPanelActive() ?? true;
}

/**
 * Reads an open record again when it is shown: when its view opens over a
 * cached copy, and each time its split comes forward. Archiving sends
 * teammates no event, so a record left open in a split would otherwise keep
 * its old copy; the new read gives a member the unavailable state and an
 * admin the archived record.
 */
export function refreshRecordWhenShown(
  record: CrmQuery<unknown>,
  shown: () => boolean = splitShown()
) {
  createEffect(
    on(shown, (now, before) => {
      if (!now || before || record.data === undefined) return;
      fireAndForget(record.refetch(), 'crm');
    })
  );
}

/**
 * Reads the record again, sharing a read already under way, so lists that fail
 * together read it once.
 */
export function createRecordRead(record: CrmQuery<unknown>) {
  let reading: Promise<void> | undefined;
  const read = async () => {
    try {
      await record.refetch();
    } finally {
      reading = undefined;
    }
  };
  return () => {
    reading ??= read();
    fireAndForget(reading, 'crm');
  };
}
