import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import type { CallRecordingStatus } from './create-call-recording';

/** How long a change to the recording says so before its status shows again. */
export const RECORDING_NOTICE_MS = 4000;

/**
 * What a recording control says for a moment after the recording changed:
 * Recording resumed, Recording started (after a delete), or Recording
 * deleted (then Not recording).
 */
export type RecordingNotice = 'resumed' | 'started' | 'deleted';

/** The notice a change from `previous` to `status` shows, if any. */
export function recordingNotice(
  status: CallRecordingStatus,
  previous: CallRecordingStatus | undefined
): RecordingNotice | undefined {
  if (!previous || previous === status) return undefined;
  if (status === 'discarded') return previous === 'off' ? undefined : 'deleted';
  if (status !== 'recording') return undefined;
  if (previous === 'stopped') return 'resumed';
  if (previous === 'discarded') return 'started';
  return undefined;
}

/**
 * The notice the recording's controls show for a moment after it changed. A
 * change the server refused goes back without a word, and the end of the
 * owner's wait keeps what it showed. Someone who joins after a change sees
 * its status only.
 */
export function createRecordingNotice(
  status: Accessor<CallRecordingStatus>,
  pending: Accessor<boolean>
) {
  const [notice, setNotice] = createSignal<RecordingNotice>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  createEffect(
    on(
      () => [status(), pending()] as const,
      ([now, waiting], previous) => {
        // Only the wait ended: the change it showed stands.
        if (previous && previous[0] === now) return;
        clearTimeout(timer);
        const refused = previous?.[1] === true && !waiting;
        const next = refused ? undefined : recordingNotice(now, previous?.[0]);
        setNotice(next);
        if (!next) return;
        timer = setTimeout(() => setNotice(undefined), RECORDING_NOTICE_MS);
      }
    )
  );
  return notice;
}
