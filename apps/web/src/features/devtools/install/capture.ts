import { isPrivateCallPage } from '@app/lib/analytics/analytics';
import { createLocalClient, registerDevtoolsSource } from '@app/lib/devtools';
import { makePersistedState } from '@app/lib/persistence';
import { createSignal } from 'solid-js';
import { z } from 'zod';
import { buildCapture } from '../capture/capture-file';
import { createRecorder } from '../capture/recorder';
import { CAPTURE_SOURCE, captureExportSchema } from '../core/capture';

const RECORDING_STORAGE_KEY = 'macro:devtools:capture:recording';

/** Whether the session is recorded. The user's choice holds across visits. */
const [recording, storeRecording] = makePersistedState(createSignal(true), {
  storages: {
    restore: () => {
      const stored = localStorage.getItem(RECORDING_STORAGE_KEY);
      if (stored === null) return undefined;
      const parsed = z.boolean().safeParse(JSON.parse(stored));
      return parsed.success ? parsed.data : undefined;
    },
    write: (value) =>
      localStorage.setItem(RECORDING_STORAGE_KEY, JSON.stringify(value)),
  },
});

/**
 * The `capture` source: records the session while devtools is on and the
 * user has not paused it, and builds the capture file.
 */
export default function install(): () => void {
  const recorder = createRecorder({ isPrivatePage: isPrivateCallPage });
  if (recording()) recorder.start();

  const unregister = registerDevtoolsSource({
    id: CAPTURE_SOURCE,
    title: 'Capture',
    snapshot: () => ({ recording: recording(), ...recorder.stats() }),
    actions: {
      setRecording(args) {
        const on = z.boolean().parse(args);
        storeRecording(on);
        if (on) recorder.start();
        else recorder.stop();
        return null;
      },
      async export(args) {
        const { mode } = captureExportSchema.parse(args);
        return await buildCapture(createLocalClient(), recorder.events(mode));
      },
    },
  });

  return () => {
    recorder.stop();
    unregister();
  };
}
